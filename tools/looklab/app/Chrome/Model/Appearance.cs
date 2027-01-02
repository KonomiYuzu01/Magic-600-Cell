using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The occasions that have a small mark (owner, 2 October 2026), each with a switch of its own. The smaller moment, when the
// colours are restored, goes with the whole puzzle.
public static class Occasions
{
    public const string All = "all", Insertion = "first_insertion", Block = "first_block", Orbit = "orbit", Whole = "whole";
    public static readonly IReadOnlyList<(string Id, string Label)> Each = new[] { (Insertion, "First insertion"), (Block, "First block"), (Orbit, "Finished orbit"), (Whole, "Whole puzzle") };
    // The occasion of one of the Learn pane's places (LearnLadder.RewardSlots).
    public static string Of(string slot) => slot == "moment.whole_puzzle" ? Whole : slot.Substring(slot.LastIndexOf('.') + 1);
}

// What the solver set about sound: all of it on or off, its level, or null for the program's own, and each cue that they
// switched by hand. Which cues there are, and what each is by itself, is the table's (design/sound-events.json).
public sealed class SoundChoice
{
    public const int Loudest = 10;
    private readonly SortedDictionary<string, bool> cues = new(StringComparer.Ordinal);
    private int? level;
    public bool Muted { get; set; }
    public int? Level { get => level; set => level = value is null or (>= 0 and <= Loudest) ? value : throw J.Error("sound.level", "outside 0..10"); }
    public IReadOnlyDictionary<string, bool> Cues => cues;
    public static bool IsCue(string name) => System.Text.RegularExpressions.Regex.IsMatch(name, @"\Acue\.[a-z0-9_]+\z");
    // What a stored line of the choice is called where the solver's own changes are listed; null for any other line.
    public static string? Words(string name) => name == "sound" ? "Sound" : name == "sound.level" ? "Sound level" : IsCue(name) ? "Sound: " + name.Substring("cue.".Length).Replace('_', ' ') : null;
    public void Set(string cue, bool on) => cues[IsCue(cue) ? cue : throw J.Error(cue, "not a cue")] = on;
    internal void Take(SoundChoice other)
    {
        (Muted, level) = (other.Muted, other.level);
        cues.Clear();
        foreach (var cue in other.cues) cues[cue.Key] = cue.Value;
    }
}

// What the user has chosen for the look of the chrome: theme family, density, display scale, high contrast,
// scene look and the tuning knobs of each family (ADR-D01.35, ADR-D01.45, ADR-D01.49, ADR-D01.50). It names
// tokens and knob values only; every colour and size is resolved from the design data.
public sealed class Appearance
{
    public string Theme { get; private set; }
    public string Density { get; private set; }
    public double DisplayScale { get; private set; } = 1;
    public bool HighContrast { get; set; }
    public bool OtherCharacter { get; set; }
    public bool ReducedMotion { get; set; }
    // K2 (the owner, Q15.4): how much moves. None is reduced motion, so there is one setting of it, by whichever control it was made.
    private bool full;
    public Movements Movements { get => ReducedMotion ? Movements.None : full ? Movements.Full : Movements.Quiet; set { ReducedMotion = value == Movements.None; if (!ReducedMotion) full = value == Movements.Full; } }
    public bool Rewards { get; set; } = true;
    // K2 SM-01: Rewards is the switch of all the small marks, and each occasion has its own. Neither hides more than a drawing.
    private readonly SortedSet<string> unmarked = new(StringComparer.Ordinal);
    public bool Marks(string occasion) => Rewards && MarkOn(occasion);
    public bool MarkOn(string occasion) => !unmarked.Contains(occasion);
    public void SetMark(string occasion, bool on)
    {
        if (Occasions.Each.All(o => o.Id != occasion)) throw J.Error(occasion, "unknown occasion");
        if (on) unmarked.Remove(occasion); else unmarked.Add(occasion);
    }
    // K2 SM-12: one instance for as long as the appearance lives, which the sounds read.
    public SoundChoice Sound { get; } = new();
    // K2: whether the buttons show beside the selected piece (PieceButtons).
    public bool PieceButtons { get; set; } = true;
    // K2 (the owner, 31 December 2026, Q12.1): whether a marked piece out of sight has a sign at its view's edge (EdgeSigns).
    public bool EdgeSigns { get; set; } = true;
    // K2 (the owner, 31 December 2026, Q5.1): when the check list opens by itself before a commit.
    public CheckListOpens CheckList { get; set; } = CheckListOpens.Long;
    // K2: how the pieces outside the focus layer show (FilterRest). It is a look at the puzzle and no part of an arrangement, so
    // neither the stored appearance nor its undo has it.
    public InactiveMode LeftOut { get; set; } = InactiveMode.Dimmed;
    // K2 hooks: how much of each command row's face controls show; Quiet matches today's picture.
    public FaceStep FaceStep { get; set; } = FaceStep.Quiet;
    // Q3.1: short names under icon buttons until used five times, kept with the program's settings.
    public ButtonNames ButtonNames { get; } = new();
    // The scale of the display the window is on, set by the host and not stored: the user's display scale
    // multiplies it, so the same stored appearance reads the same on a dense and on a plain screen.
    public double SystemScale { get; private set; } = 1;
    public double EffectiveScale => Math.Clamp(DisplayScale * SystemScale, .5, 4);
    public void SetSystemScale(double scale) { if (!(scale >= .5 && scale <= 4)) throw J.Error("systemScale", "outside 0.5..4"); SystemScale = scale; }
    public string SceneLook { get; private set; } = ThemeFamily.SceneLooks[0];
    private readonly DesignSystem system;
    private readonly IReadOnlyList<ThemeFamily> themes;
    private readonly SortedDictionary<string, SortedDictionary<string, double>> knobs = new(StringComparer.Ordinal);

    public Appearance(DesignSystem system, IReadOnlyList<ThemeFamily> themes)
    {
        if (themes.Count == 0) throw J.Error("themes", "at least one theme family required");
        this.system = system; this.themes = themes;
        Theme = themes[0].Id; Density = system.ShippedDensity;
    }

    public IReadOnlyList<ThemeFamily> Themes => themes;
    public ThemeFamily Family => themes.First(t => t.Id == Theme);
    public double Knob(string id) => knobs.TryGetValue(Theme, out var set) && set.TryGetValue(id, out double v) ? v : Family.Knobs[id].Default;
    public bool Tuned => knobs.TryGetValue(Theme, out var set) && set.Any(k => k.Value != Family.Knobs[k.Key].Default);

    // The theme follows the system's light or dark setting until a choice is stored (ADR-D01.50).
    public void FollowSystem(bool dark) => Theme = themes.FirstOrDefault(t => t.Scheme == (dark ? "dark" : "light"))?.Id ?? Theme;
    public void SetTheme(string id) { if (themes.All(t => t.Id != id)) throw J.Error(id, "unknown theme family"); Theme = id; }
    public void SetDensity(string preset) { system.Density(preset, DisplayScale); Density = preset; }
    public void SetDisplayScale(double scale) { system.Density(Density, scale); DisplayScale = scale; }
    public void SetSceneLook(string look) { if (!ThemeFamily.SceneLooks.Contains(look)) throw J.Error(look, "unknown scene look"); SceneLook = look; }

    public void SetKnob(string id, double value) => SetKnob(Family, id, value);
    private void SetKnob(ThemeFamily family, string id, double value)
    {
        if (!family.Knobs.TryGetValue(id, out Knob? knob)) throw J.Error(id, "unknown knob");
        if (!double.IsFinite(value) || value < knob.Min || value > knob.Max) throw J.Error(id, "outside its range");
        if (!knobs.TryGetValue(family.Id, out var set)) knobs[family.Id] = set = new SortedDictionary<string, double>(StringComparer.Ordinal);
        set[id] = value;
    }

    public void ResetKnobs() => knobs.Remove(Theme);

    // ADR-D01.50's advanced overrides (B31): semantic roles of the family in force, each an OkLCH colour.
    private readonly SortedDictionary<string, SortedDictionary<string, Oklch>> overrides = new(StringComparer.Ordinal);
    private static readonly IReadOnlyDictionary<string, Oklch> NoOverrides = new SortedDictionary<string, Oklch>(StringComparer.Ordinal);
    public DesignSystem System => system;
    public IReadOnlyDictionary<string, Oklch> Overrides => overrides.TryGetValue(Theme, out var set) ? set : NoOverrides;
    public void SetOverride(string role, Oklch c) => SetOverride(Family, role, c);
    private void SetOverride(ThemeFamily family, string role, Oklch c)
    {
        if (!system.Roles.ContainsKey(role)) throw J.Error(role, "not a semantic role");
        if (!(c.L >= 0 && c.L <= 1 && c.C >= 0 && c.C <= .4 && c.H >= 0 && c.H <= 360)) throw J.Error(role, "outside OkLCH ranges (L 0..1, C 0..0.4, h 0..360)");
        if (!overrides.TryGetValue(family.Id, out var set)) overrides[family.Id] = set = new SortedDictionary<string, Oklch>(StringComparer.Ordinal);
        set[role] = c;
    }
    public void ResetOverride(string role) { if (overrides.TryGetValue(Theme, out var set) && set.Remove(role) && set.Count == 0) overrides.Remove(Theme); }
    public void ResetOverrides() => overrides.Remove(Theme);

    public TokenSet Resolve() => new(system, Family, Density, EffectiveScale,
        ThemeFamily.KnobIds.ToDictionary(id => id, Knob), Overrides.Count > 0 ? Overrides : null, HighContrast) { OtherCharacter = OtherCharacter, ReducedMotion = ReducedMotion, FullMotion = full && !ReducedMotion, FaceStep = FaceStep, ButtonNames = ButtonNames };

    private static string N(double v) => v.ToString("R", CultureInfo.InvariantCulture);

    // One line per setting, in a fixed order.
    public string Store()
    {
        var lines = new List<string> { "theme=" + Theme, "density=" + Density, "scale=" + N(DisplayScale), "contrast=" + (HighContrast ? "high" : "standard"), "scene=" + SceneLook };
        if (OtherCharacter) lines.Add("character=other");
        if (ReducedMotion) lines.Add("motion=reduced");
        if (full) lines.Add("movements=full");
        if (!Rewards) lines.Add("rewards=off");
        foreach (string occasion in unmarked) lines.Add($"rewards.{occasion}=off");
        if (Sound.Muted) lines.Add("sound=off");
        if (Sound.Level is { } level) lines.Add("sound.level=" + level.ToString(CultureInfo.InvariantCulture));
        foreach (var cue in Sound.Cues) lines.Add($"{cue.Key}={(cue.Value ? "on" : "off")}");
        if (!PieceButtons) lines.Add("buttons=off");
        if (!EdgeSigns) lines.Add("signs=off");
        if (CheckList != CheckListOpens.Long) lines.Add("checklist=" + CheckList.ToString().ToLowerInvariant());
        if (FaceStep != FaceStep.Quiet) lines.Add("faces=" + FaceStep.ToString().ToLowerInvariant());
        foreach (var family in knobs) foreach (var knob in family.Value) lines.Add($"knob.{family.Key}.{knob.Key}={N(knob.Value)}");
        foreach (var family in overrides) foreach (var o in family.Value) lines.Add($"override.{family.Key}.{o.Key}={N(o.Value.L)} {N(o.Value.C)} {N(o.Value.H)}");
        return string.Join("\n", lines);
    }

    // A stored appearance put back in place (the layout history's undo), whole or refused whole: hosts that hold this
    // instance keep it.
    public void Restore(string stored)
    {
        Appearance kept = Parse(stored, system, themes);
        Theme = kept.Theme; Density = kept.Density; DisplayScale = kept.DisplayScale; HighContrast = kept.HighContrast; SceneLook = kept.SceneLook;
        OtherCharacter = kept.OtherCharacter; ReducedMotion = kept.ReducedMotion; full = kept.full; Rewards = kept.Rewards; PieceButtons = kept.PieceButtons; EdgeSigns = kept.EdgeSigns; CheckList = kept.CheckList; FaceStep = kept.FaceStep;
        unmarked.Clear(); unmarked.UnionWith(kept.unmarked); Sound.Take(kept.Sound);
        knobs.Clear();
        foreach (var family in kept.knobs) knobs[family.Key] = new SortedDictionary<string, double>(family.Value, StringComparer.Ordinal);
        overrides.Clear();
        foreach (var family in kept.overrides) overrides[family.Key] = new SortedDictionary<string, Oklch>(family.Value, StringComparer.Ordinal);
    }

    // A stored appearance is applied whole or refused whole.
    public static Appearance Parse(string stored, DesignSystem system, IReadOnlyList<ThemeFamily> themes)
    {
        var result = new Appearance(system, themes);
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (string line in stored.Split('\n'))
        {
            int cut = line.IndexOf('=');
            if (cut <= 0) throw J.Error("appearance", "expected name=value lines");
            string name = line.Substring(0, cut), value = line.Substring(cut + 1);
            if (!seen.Add(name)) throw J.Error(name, "repeated setting");
            double Number() => double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out double v) ? v : throw J.Error(name, "expected a number");
            string[] parts = name.Split('.');
            if (name == "theme") result.SetTheme(value);
            else if (name == "density") result.Density = system.Densities.Contains(value) ? value : throw J.Error(value, "unknown density preset");
            else if (name == "scale") result.DisplayScale = Number();
            else if (name == "contrast") result.HighContrast = value == "high" ? true : value == "standard" ? false : throw J.Error(name, "expected high or standard");
            else if (name == "scene") result.SetSceneLook(value);
            else if (name == "character" && value == "other") result.OtherCharacter = true;
            else if (name == "motion" && value == "reduced") result.ReducedMotion = true;
            else if (name == "movements" && value == "full") result.full = true;
            else if (name == "rewards" && value == "off") result.Rewards = false;
            else if (parts.Length == 2 && parts[0] == "rewards" && value == "off") result.SetMark(parts[1], false);
            else if (name == "sound" && value == "off") result.Sound.Muted = true;
            else if (name == "sound.level") result.Sound.Level = int.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out int loud) ? loud : throw J.Error(name, "expected a level");
            else if (SoundChoice.IsCue(name) && value is "on" or "off") result.Sound.Set(name, value == "on");
            else if (name == "buttons" && value == "off") result.PieceButtons = false;
            else if (name == "signs" && value == "off") result.EdgeSigns = false;
            else if (name == "checklist" && value is "never" or "always") result.CheckList = value == "never" ? CheckListOpens.Never : CheckListOpens.Always;
            else if (name == "faces" && value is "quiet" or "named" or "full") result.FaceStep = value == "named" ? FaceStep.Named : value == "full" ? FaceStep.Full : FaceStep.Quiet;
            else if (parts.Length == 3 && parts[0] == "knob" && themes.FirstOrDefault(t => t.Id == parts[1]) is { } family) result.SetKnob(family, parts[2], Number());
            // A role name has dots of its own: override.<family>.<role>=L C h.
            else if (parts.Length >= 3 && parts[0] == "override" && themes.FirstOrDefault(t => t.Id == parts[1]) is { } tuned)
            {
                string[] lch = value.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                double At(int i) => lch.Length == 3 && double.TryParse(lch[i], NumberStyles.Float, CultureInfo.InvariantCulture, out double v) ? v : throw J.Error(name, "expected L C h");
                result.SetOverride(tuned, name.Substring(("override." + parts[1] + ".").Length), new Oklch(At(0), At(1), At(2)));
            }
            else throw J.Error(name, "unknown setting");
        }
        system.Density(result.Density, result.DisplayScale);
        return result;
    }
}
