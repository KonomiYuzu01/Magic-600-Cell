using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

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

    public static Setting? Named(IReadOnlyList<Setting>? all, string? id) => id == null ? null : all?.FirstOrDefault(s => s.Id == id);

    // Why settings.show cannot run with this argument, or null.
    public static string? Reason(IReadOnlyList<Setting>? all, string? argument) =>
        string.IsNullOrWhiteSpace(argument) ? NeedsSetting : Named(all, argument) == null ? "no setting is named " + argument : null;

    // A palette row of the group: settings.show with a setting's id.
    public static bool IsRow(PaletteRow row) => row.Command == Row && row.Argument != null;

    // The role a setting's id names, where it is a role's colour; null otherwise.
    public static string? RoleOf(Setting setting) => setting.Id.StartsWith("tuning.role.", StringComparison.Ordinal) ? setting.Id.Substring("tuning.role.".Length) : null;
}
