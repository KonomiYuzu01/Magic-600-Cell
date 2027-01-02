using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D03.9 (A19; T1-Q5 (a); D03-F-16; ADR-D01.44): one setting as the search and the marks read it: the panel that
// holds its live control, the control's name there, and the value in force and the default, both as the panel writes
// them. A setting is read here and changed only by its own control or its own row.
public sealed record Setting(string Id, string Area, string Label, string Panel, string Control, string Value, string Default, bool ThisRun = false)
{
    public bool Differs => !string.Equals(Value, Default, StringComparison.Ordinal);
    // The palette row's label, and the words of the mark's tooltip.
    public string Line => Label + ": " + Value;
    public string DefaultLine => ThisRun ? (Differs ? "For this run only. Default: " + Default : "For this run only") : Differs ? "Changed. Default: " + Default : "At its default";
    public string Help => $"Opens {Area} at this setting. {DefaultLine}.";
    // What a search matches besides the label: the group, the area, the id, and "changed" while the value differs.
    public string Words => SettingsList.Group + " " + Area + " " + Id + (Differs ? " changed" : "");
}

// The keys' settings as the host that holds the keys reads them. Store says whether the host keeps the solver's own
// bindings and radial menus: sample data does, and the keymap store is K2's.
public sealed record KeySettings(string KeySet, bool Disclosure, bool DisclosureDefault, bool Store = false, int OwnBindings = 0, int OwnRadials = 0)
{
    public string Own => OwnBindings == 0 && OwnRadials == 0 ? SettingsList.None
        : string.Join(", ", new[] { SettingsList.Count(OwnBindings, "key"), SettingsList.Count(OwnRadials, "radial menu") }.Where(part => part.Length > 0));
}

// Every setting of appearance, motion, keys and tuning as one list, in the panels' order. The palette's "Settings"
// group lists it (PaletteModel.Settings), each row running settings.show with the setting's id, which opens the panel
// at the setting's live control; each panel draws the mark beside a control whose value differs from its default.
public static class SettingsList
{
    public const string Group = "Settings", Row = "settings.show", Mark = "*", None = "none";
    public const string AppearanceArea = "Appearance", MotionArea = "Motion", KeysArea = "Keys", TuningArea = "Tuning";
    public const string AppearancePanel = "appearance", KeysPanel = "keymap";
    public const string KeySetControl = "KeyMapSet", DisclosureControl = "KeyMapDisclosure", OwnControl = "KeyMapOwn", RewardsControl = "Rewards", ButtonsControl = "PieceButtonsSwitch", SignsControl = "EdgeSignsSwitch", CheckListLabel = "Check list";
    public const string NeedsSetting = "it needs a setting, such as appearance.density";

    // An id in words: blackLevel reads "Black level".
    public static string Title(string id) => char.ToUpperInvariant(id[0]) + string.Concat(id.Skip(1).Select(c => char.IsUpper(c) ? " " + char.ToLowerInvariant(c) : c.ToString()));
    public static string KnobText(Knob knob, double value) => value.ToString(knob.Max - knob.Min > 10 ? "0" : "0.000", CultureInfo.InvariantCulture);
    public static string Scale(double scale) => scale.ToString("0.00", CultureInfo.InvariantCulture) + "x";
    public static string OnOff(bool on) => on ? "on" : "off";
    public static string MarkControl(string occasion) => RewardsControl + "_" + occasion;
    public static string RoleControl(string role) => "TuningRole_" + role.Replace('.', '_');
    public static string RoleText(Oklch c) => string.Join(" ", new[] { c.L, c.C, c.H }.Select(v => v.ToString("0.###", CultureInfo.InvariantCulture)));
    internal static string Count(int n, string noun) => n == 0 ? "" : n == 1 ? "1 " + noun : $"{n} {noun}s";

    // The name of the Appearance panel's choice for a label: the panel names the control by it, and the list finds it.
    public static string ChoiceControl(string label) => label.Replace(" ", "") + "Choice";

    // The settings in force. `keys` is null where no key map is mounted; `tuning` says whether the tuning panel is,
    // which holds the knobs and the role overrides there (without it the Appearance panel holds the knobs, and the
    // roles have no control); `startTheme` is the family the window started with, where the host follows the system.
    public static IReadOnlyList<Setting> Of(Appearance look, KeySettings? keys = null, bool tuning = false, string? startTheme = null, Func<string, bool>? thisRun = null)
    {
        var all = new List<Setting>();
        ThemeFamily family = look.Family, first = look.Themes.FirstOrDefault(t => t.Id == startTheme) ?? look.Themes[0];
        void Add(string id, string area, string label, string panel, string control, string value, string usual) => all.Add(new Setting(id, area, label, panel, control, value, usual, thisRun?.Invoke(id) == true));
        Add("appearance.theme", AppearanceArea, "Theme", AppearancePanel, ChoiceControl("Theme"), family.Name, first.Name);
        Add("appearance.density", AppearanceArea, "Density", AppearancePanel, ChoiceControl("Density"), Title(look.Density), Title(look.System.ShippedDensity));
        Add("appearance.scale", AppearanceArea, "Display scale", AppearancePanel, "ScaleSlider", Scale(look.DisplayScale), Scale(1));
        Add("appearance.contrast", AppearanceArea, "High contrast", AppearancePanel, "HighContrast", OnOff(look.HighContrast), OnOff(false));
        Add("appearance.character", AppearanceArea, "Comparison character", AppearancePanel, "OtherCharacter", OnOff(look.OtherCharacter), OnOff(false));
        Add("appearance.scene", AppearanceArea, "Scene look", AppearancePanel, ChoiceControl("Scene look"), Title(look.SceneLook), Title(ThemeFamily.SceneLooks[0]));
        Add("appearance.rewards", AppearanceArea, "Rewards", AppearancePanel, RewardsControl, OnOff(look.Rewards), OnOff(true));
        foreach (var (occasion, label) in Occasions.Each) Add("appearance.rewards." + occasion, AppearanceArea, "Rewards: " + label.ToLowerInvariant(), AppearancePanel, MarkControl(occasion), OnOff(look.MarkOn(occasion)), OnOff(true));
        Add("appearance.buttons", AppearanceArea, "Buttons beside a piece", AppearancePanel, ButtonsControl, OnOff(look.PieceButtons), OnOff(true));
        Add("appearance.signs", AppearanceArea, Chrome.EdgeSigns.Setting, AppearancePanel, SignsControl, OnOff(look.EdgeSigns), OnOff(true));
        Add("appearance.checklist", AppearanceArea, CheckListLabel, AppearancePanel, ChoiceControl(CheckListLabel), Chrome.CheckList.Words(look.CheckList), Chrome.CheckList.Words(CheckListOpens.Long));
        Add("motion.reduced", MotionArea, "Reduced motion", AppearancePanel, "ReducedMotion", OnOff(look.ReducedMotion), OnOff(false));
        Add("motion.movements", MotionArea, MovementWords.Setting, AppearancePanel, ChoiceControl(MovementWords.Setting), MovementWords.Of(look.Movements), MovementWords.Of(Movements.Quiet));
        if (keys != null) all.AddRange(OfKeys(keys));
        foreach (string id in ThemeFamily.KnobIds)
        {
            Knob knob = family.Knobs[id];
            Add("tuning.knob." + id, TuningArea, Title(id), tuning ? Tuning.PanelId : AppearancePanel, tuning ? "TuningKnob_" + id : id + "Knob", KnobText(knob, look.Knob(id)), KnobText(knob, knob.Default));
        }
        if (tuning)
            foreach (string role in family.Roles.Keys)
                Add("tuning.role." + role, TuningArea, "Colour of " + role, Tuning.PanelId, RoleControl(role), look.Overrides.TryGetValue(role, out Oklch c) ? RoleText(c) : "shipped", "shipped");
        return all;
    }

    // The keys' settings: the key set, the new-key marks and, where the host keeps them, the solver's own bindings.
    public static IReadOnlyList<Setting> OfKeys(KeySettings keys)
    {
        var all = new List<Setting>
        {
            new("keys.set", KeysArea, "Key set", KeysPanel, KeySetControl, keys.KeySet, KeySets.Default),
            new("keys.disclosure", KeysArea, "New-key marks", KeysPanel, DisclosureControl, OnOff(keys.Disclosure), OnOff(keys.DisclosureDefault)),
        };
        if (keys.Store) all.Add(new Setting("keys.own", KeysArea, "Your own bindings", KeysPanel, OwnControl, keys.Own, None));
        return all;
    }

    // A switch that another part holds (P11: the summary of Review; P7: a cell that runs again), as a line of the list. On is its usual state.
    public const string ReviewArea = "Review", SettingsPanel = "settings", SummarySetting = "review.summary";
    public static Setting Switch(string id, string area, string label, bool on, bool usual = true) => new(id, area, label, SettingsPanel, "Switch_" + id.Replace('.', '_'), OnOff(on), OnOff(usual));
    public static Setting Summary(bool on) => Switch(SummarySetting, ReviewArea, "Summary first", on);

    /// <summary>Sets one setting of the look back to its default, and nothing else. False: it is not the look's, so its own part does it.</summary>
    public static bool SetBack(Appearance look, string id, string? startTheme = null)
    {
        const string marks = "appearance.rewards.", knob = "tuning.knob.", role = "tuning.role.";
        switch (id)
        {
            case "appearance.theme": look.SetTheme((look.Themes.FirstOrDefault(t => t.Id == startTheme) ?? look.Themes[0]).Id); return true;
            case "appearance.density": look.SetDensity(look.System.ShippedDensity); return true;
            case "appearance.scale": look.SetDisplayScale(1); return true;
            case "appearance.contrast": look.HighContrast = false; return true;
            case "appearance.character": look.OtherCharacter = false; return true;
            case "appearance.scene": look.SetSceneLook(ThemeFamily.SceneLooks[0]); return true;
            case "appearance.rewards": look.Rewards = true; return true;
            case "appearance.buttons": look.PieceButtons = true; return true;
            case "appearance.signs": look.EdgeSigns = true; return true;
            case "appearance.checklist": look.CheckList = CheckListOpens.Long; return true;
            case "motion.reduced": look.ReducedMotion = false; return true;
            // The two are one state: "none" is reduced motion, so the usual amount of movement ends it.
            case "motion.movements": look.Movements = Movements.Quiet; return true;
        }
        if (id.StartsWith(marks, StringComparison.Ordinal) && Occasions.Each.Any(one => one.Id == id[marks.Length..])) { look.SetMark(id[marks.Length..], true); return true; }
        if (id.StartsWith(knob, StringComparison.Ordinal) && look.Family.Knobs.TryGetValue(id[knob.Length..], out Knob? set)) { look.SetKnob(id[knob.Length..], set.Default); return true; }
        if (id.StartsWith(role, StringComparison.Ordinal) && look.Family.Roles.ContainsKey(id[role.Length..])) { look.ResetOverride(id[role.Length..]); return true; }
        return false;
    }

    public static Setting? Named(IReadOnlyList<Setting>? all, string? id) => id == null ? null : all?.FirstOrDefault(s => s.Id == id);

    // Why settings.show cannot run with this argument, or null.
    public static string? Reason(IReadOnlyList<Setting>? all, string? argument) =>
        string.IsNullOrWhiteSpace(argument) ? NeedsSetting : Named(all, argument) == null ? "no setting is named " + argument : null;

    // A palette row of the group: settings.show with a setting's id.
    public static bool IsRow(PaletteRow row) => row.Command == Row && row.Argument != null;

    // The role a setting's id names, where it is a role's colour; null otherwise.
    public static string? RoleOf(Setting setting) => setting.Id.StartsWith("tuning.role.", StringComparison.Ordinal) ? setting.Id.Substring("tuning.role.".Length) : null;
}

// The words of a search on a page: each of them stands somewhere in the texts, in any order.
public static class WordSearch
{
    public static bool Has(IReadOnlyList<string> words, params string?[] texts) => words.All(word => texts.Any(text => text?.Contains(word, StringComparison.OrdinalIgnoreCase) == true));
    public static string[] Of(string? query) => (query ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
}

// A text of another author that the solver agreed to (ADR-D01.32): it runs by this consent for exactly these bytes. Words is what it may do, as the sheet
// said it.
public sealed record Consent(string Digest, string Module, string Words, DateTimeOffset Since)
{
    /// <summary>One of the "consents" of m6h_overlay_copies' list, or null for one that was taken back.</summary>
    public static Consent? Read(JsonElement one)
    {
        string? Text(string name) => one.GetProperty(name) is { ValueKind: JsonValueKind.String } text && text.GetString() is { Length: > 0 } said ? said : null;
        if (one.GetProperty("withdrawn").ValueKind != JsonValueKind.Null || one.GetProperty("agreed").ValueKind != JsonValueKind.Number) return null;
        string[] words = one.GetProperty("capabilities").EnumerateArray().Select(word => word.GetString() is { } said && PackageManifest.Known.TryGetValue(said, out string? plain) ? plain : word.GetString() ?? "").ToArray();
        return new(Text("digest") ?? throw new FormatException("a consent without a digest"), Text("title") ?? Text("id") ?? "A script of another author", words.Length == 0 ? "It asks for nothing" : string.Join("; ", words),
            DateTimeOffset.FromUnixTimeSeconds(one.GetProperty("agreed").GetInt64()));
    }
    public string Withdraw => JsonSerializer.Serialize(new { @do = "withdraw", digest = Digest });
}

// What the page of the settings asks of the window. It reads the settings where they live each time and keeps no copy of one.
public interface ISettingsHost
{
    IReadOnlyList<Setting> All();
    // Sets one back by its own control or row, as the solver's own act. Null: done. Else why not.
    string? Back(Setting setting, UserEvent asked);
    // The consents, or why they cannot be listed.
    (IReadOnlyList<Consent>? All, string? Why) Consents();
    string? Withdraw(Consent consent, UserEvent asked);
}

// A line of the page: a setting or a consent, never both.
public sealed record SettingsLine(string Id, string Area, string Text, string Detail, bool Marked, Setting? Setting, Consent? Consent)
{
    public string? Act => Consent != null ? SettingsPage.TakeBack : Marked ? SettingsPage.SetBack : null;
}

// The one page of the settings (window package P11; ADR-D01.44, .32): areas, a search over all of them, a mark where a value is not the
// usual one, and the consents. Delete sets the chosen line back.
public sealed class SettingsPage(ISettingsHost host)
{
    public const string SetBack = "Set back", TakeBack = "Take back", ConsentArea = "Packages of others", Usual = "it is at its default already", NoLine = "no line is chosen";
    private string query = ""; private string? area;
    public event Action? Changed;
    public string Query { get => query; set { if (query == value) return; query = value; Keep(); } }
    // The one area that is shown, or null for all.
    public string? Area { get => area; set { if (area == value) return; area = value; Keep(); } }
    public string? Chosen { get; private set; }
    public string? Line { get; private set; }

    private void Say(string? line) { Line = line; Safe.Raise(Changed); }
    // A line that the search leaves out is not the one that Delete is for.
    private void Keep() { if (Chosen != null && Lines().All(one => one.Id != Chosen)) Chosen = null; Say(null); }

    private IReadOnlyList<SettingsLine> Every()
    {
        var all = host.All().Select(one => new SettingsLine(one.Id, one.Area, one.Line, one.DefaultLine, one.Differs, one, null)).ToList();
        if (host.Consents().All is { } given) all.AddRange(given.Select(one => new SettingsLine("consent." + one.Digest, ConsentArea, one.Module, $"{one.Words}. Agreed on {one.Since.ToString("d MMMM yyyy", CultureInfo.InvariantCulture)}", false, null, one)));
        return all;
    }
    // Why the consents are not in the list, or null.
    public string? ConsentsNote => host.Consents().Why;

    public IReadOnlyList<string> Areas => Every().Select(one => one.Area).Distinct().ToArray();
    public IReadOnlyList<SettingsLine> Lines()
    {
        string[] words = WordSearch.Of(query);
        return Every().Where(one => (area == null || one.Area == area) && WordSearch.Has(words, one.Text, one.Detail, one.Area, one.Id, one.Setting?.Words)).ToArray();
    }

    /// <summary>How many settings are not at their default and are not in the list now, in words, or null.</summary>
    public string? Outside
    {
        get
        {
            HashSet<string> shown = Lines().Select(one => one.Id).ToHashSet(StringComparer.Ordinal);
            int n = Every().Count(one => one.Marked && !shown.Contains(one.Id));
            return n == 0 ? null : n == 1 ? "1 more changed setting is not in this list" : $"{n} more changed settings are not in this list";
        }
    }

    public void Choose(string? id) { Chosen = Lines().Any(one => one.Id == id) ? id : null; Say(null); }

    /// <summary>Delete, or the press beside the line: sets the chosen line back, or takes the consent back.</summary>
    public void Back(UserEvent asked)
    {
        if (Chosen == null || Lines().FirstOrDefault(one => one.Id == Chosen) is not { } line) { Say(NoLine); return; }
        if (line.Consent is { } consent)
        {
            string? kept = host.Withdraw(consent, asked);
            Say(kept != null ? $"{consent.Module}: {kept}" : $"{consent.Module} does not run until you agree again");
            return;
        }
        if (!line.Marked) { Say($"{line.Setting!.Label}: {Usual}"); return; }
        string? why = host.Back(line.Setting!, asked);
        // What the setting itself says now, and not what was asked for.
        Setting? now = host.All().FirstOrDefault(one => one.Id == line.Id);
        Say(why != null ? $"{line.Setting!.Label} stays: {why}" : now is { Differs: false } ? now.Line : $"{line.Setting!.Label} did not change");
    }
}
