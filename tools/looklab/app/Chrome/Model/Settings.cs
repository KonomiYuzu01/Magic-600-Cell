using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D03.9 (A19; T1-Q5 (a); D03-F-16; ADR-D01.44): one setting as the search and the marks read it: the panel that
// holds its live control, the control's name there, and the value in force and the default, both as the panel writes
// them. A setting is read here and changed only by its own control or its own row.
public sealed record Setting(string Id, string Area, string Label, string Panel, string Control, string Value, string Default, bool ThisRun = false, string Explanation = "")
{
    public bool Differs => !string.Equals(Value, Default, StringComparison.Ordinal);
    // The palette row's label, and the words of the mark's tooltip.
    public string Line => Label + ": " + Value;
    public string DefaultLine => ThisRun ? (Differs ? "For this run only. Default: " + Default : "For this run only") : Differs ? "Changed. Default: " + Default : "At its default";
    public string Help => string.IsNullOrEmpty(Explanation) ? $"Opens {Area} at this setting. {DefaultLine}." : $"{Explanation} {DefaultLine}.";
    // What a search matches besides the label: the group, the area, the id, the explanation, and "changed" while the value differs.
    public string Words => SettingsList.Group + " " + Area + " " + Id + (string.IsNullOrEmpty(Explanation) ? "" : " " + Explanation) + (Differs ? " changed" : "");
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
public static partial class SettingsList
{
    public const string Group = "Settings", Row = "settings.show", Mark = "*", None = "none";
    public const string AppearanceArea = "Appearance", MotionArea = "Motion", KeysArea = "Keys", TuningArea = "Tuning", StyleArea = "Style", SolvingArea = "Solving", SoundArea = "Sound and marks", RoomsArea = "Rooms and layouts", OwnChangesArea = "Own changes";
    public const string AppearancePanel = "appearance", KeysPanel = "keymap";
    public const string KeySetControl = "KeyMapSet", DisclosureControl = "KeyMapDisclosure", OwnControl = "KeyMapOwn", RewardsControl = "Rewards", ButtonsControl = "PieceButtonsSwitch", SignsControl = "EdgeSignsSwitch", CheckListLabel = "Check list";
    public const string NeedsSetting = "it needs a setting, such as appearance.density";
    public const string RerunSettingId = "write.rerun", HandOverSettingId = "solving.handover", PinnedCapSettingId = "piece.pinned_cap", ShowAllPartsSettingId = "window.show_all_parts", SecondPlaceSettingId = "window.second_place", NamesSettingId = "appearance.names", StyleSettingId = "style.id";
    public const string EffectPrefix = "style.effect.", SwapPrefix = "style.swap.", SoundCuePrefix = "sound.cue.", SoundAllId = "sound.all", SoundLevelId = "sound.level";

    // P11.8: plain human names for every semantic colour role so no line ever shows a raw dotted token id or forbidden word.
    private static readonly IReadOnlyDictionary<string, string> RoleNames = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["surface.window"] = "Window surface",
        ["surface.panel"] = "Panel surface",
        ["strip.ground"] = "Strip backdrop",
        ["surface.control"] = "Control surface",
        ["surface.raised"] = "Raised surface",
        ["surface.sunken"] = "Sunken surface",
        ["border.subtle"] = "Subtle border",
        ["border.strong"] = "Strong border",
        ["text.primary"] = "Primary text",
        ["text.secondary"] = "Secondary text",
        ["text.disabled"] = "Disabled text",
        ["accent.base"] = "Accent fill",
        ["accent.strong"] = "Accent line",
        ["accent.text"] = "Text on accent",
        ["focus.ring"] = "Focus outline",
        ["grid.line"] = "Grid line",
        ["script.frame"] = "Script frame",
        ["state.committed"] = "Committed state",
        ["state.preview"] = "Preview state",
        ["state.pending"] = "Waiting state",
        ["state.stale"] = "Out-of-date state",
        ["state.invalid"] = "Refused state",
        ["state.selected"] = "Selected state",
        ["state.protected"] = "Locked state",
        ["severity.error"] = "Error mark",
        ["severity.warning"] = "Warning mark",
        ["severity.info"] = "Note mark",
        ["severity.ok"] = "Done mark",
        ["strip.cell.target"] = "Strip Target",
        ["strip.cell.occupant"] = "Strip Occupant",
        ["strip.cell.wanted"] = "Strip Wanted",
        ["strip.cell.buffer_a"] = "Strip Buffer A",
        ["strip.cell.buffer_b"] = "Strip Buffer B",
        ["strip.cell.target_frame"] = "Strip Target frame",
        ["strip.cell.residual"] = "Strip Residual",
        ["strip.next"] = "Strip Next bookmark",
        ["strip.link"] = "Strip view link",
        ["anchor.target"] = "View Target anchor",
        ["anchor.buffer_a"] = "View Buffer A anchor",
        ["anchor.buffer_b"] = "View Buffer B anchor",
        ["anchor.wanted"] = "View Wanted anchor",
        ["anchor.next"] = "View Next anchor",
        ["rail.ground"] = "Orbit rail backdrop",
        ["rail.cell.id"] = "Orbit rail id",
        ["rail.cell.group"] = "Orbit rail group sign",
        ["rail.cell.residual_level"] = "Orbit rail residual bar",
        ["rail.cell.solved"] = "Orbit rail solved mark",
        ["rail.cell.lock"] = "Orbit rail lock",
        ["rail.cell.working"] = "Orbit rail working orbit",
        ["rail.cell.next"] = "Orbit rail Next bookmark",
        ["rail.lock.none"] = "Orbit lock: none",
        ["rail.lock.partial"] = "Orbit lock: partial",
        ["rail.lock.whole"] = "Orbit lock: whole",
        ["lock.layer.open"] = "Open lock layer",
        ["lock.layer.closed"] = "Closed lock layer",
        ["lock.layer.touched"] = "Touched lock layer",
        ["rail.status.open"] = "Orbit status: open",
        ["rail.status.solved"] = "Orbit status: solved",
        ["rail.status.permitted_residual"] = "Orbit status: permitted residual",
        ["rail.status.unknown_frame"] = "Orbit status: unknown",
        ["rail.moment.complete"] = "Orbit finished moment",
        ["mark.route.draft"] = "Step row route mark",
        ["mark.route.direct"] = "Single turn route mark",
        ["draft.phase.prepare"] = "Steps: way there",
        ["draft.phase.core"] = "Steps: main act",
        ["draft.phase.cleanup"] = "Steps: way back",
        ["commit.goal.unset"] = "Goal: unset",
        ["commit.goal.met"] = "Goal: met",
        ["commit.goal.unmet"] = "Goal: unmet",
        ["commit.goal.unknown"] = "Goal: unknown",
        ["chip.check_mode.net"] = "Check mode: Net",
        ["chip.check_mode.strict"] = "Check mode: Strict",
        ["commit.status.settling"] = "Commit settling lamp",
        ["keymap.key.bound"] = "Key map: bound key",
        ["keymap.key.unbound"] = "Key map: unbound key",
        ["keymap.key.held"] = "Key map: held key",
        ["keymap.key.out_of_context"] = "Key map: other place key",
        ["keymap.key.twist"] = "Key map: turn key",
        ["lamp.idle"] = "Lamp: idle",
        ["lamp.active"] = "Lamp: active",
        ["lamp.attention"] = "Lamp: attention",
        ["syntax.keyword"] = "Script keyword",
        ["syntax.identifier"] = "Script name",
        ["syntax.type"] = "Script type",
        ["syntax.number"] = "Script number",
        ["syntax.string"] = "Script string",
        ["syntax.operator"] = "Script operator",
        ["syntax.reference"] = "Script reference",
        ["syntax.comment"] = "Script comment",
        ["numeral.undefined"] = "Undefined numeral",
        ["commit.bar.whole_only"] = "Commit bar: whole only",
        ["mark.practice"] = "Practice view mark",
        ["mark.jumble"] = "Jumble view mark",
        ["mark.preview"] = "Preview view mark",
        ["goal.segment"] = "Time line goal bar",
        ["branch.line"] = "Time line branch line",
        ["stretch.handle"] = "Time line stretch handle",
        ["step.loose"] = "Loose step",
        ["step.kept"] = "Kept step",
        ["step.bracket.there"] = "Bracket: There",
        ["step.bracket.act"] = "Bracket: Act",
        ["step.bracket.back"] = "Bracket: Back",
        ["corner.pair"] = "Corner views sign",
        ["macro.socket.target"] = "Macro Target socket",
        ["macro.socket.buffer_a"] = "Macro Buffer A socket",
        ["macro.socket.buffer_b"] = "Macro Buffer B socket",
        ["macro.socket.target_frame"] = "Macro Target frame socket",
        ["macro.socket.value"] = "Macro value socket",
        ["stencil.lies"] = "Macro in hand: moving places",
        ["stencil.held_role"] = "Macro in hand: held role",
        ["tile.1"] = "Macro tile colour 1",
        ["tile.2"] = "Macro tile colour 2",
        ["tile.3"] = "Macro tile colour 3",
        ["tile.4"] = "Macro tile colour 4",
        ["slot.tool.empty"] = "Tool slot: empty",
        ["slot.tool.pending"] = "Tool slot: running",
        ["slot.tool.ready"] = "Tool slot: ready",
        ["slot.tool.stale"] = "Tool slot: out of date",
        ["slot.tool.refused"] = "Tool slot: refused",
        ["slot.tool.budget_stopped"] = "Tool slot: within budget",
        ["slot.tool.error"] = "Tool slot: error",
        ["pattern.cap.blocked"] = "Cap: blocked",
        ["pattern.cap.closed"] = "Cap: closed",
        ["pattern.cap.at_floor"] = "Cap: at floor",
        ["pattern.cap.above_floor"] = "Cap: above floor",
        ["pattern.cut.inside_only"] = "Cut slice: inside only",
        ["pattern.cut.outside_only"] = "Cut slice: outside only",
        ["pattern.preview"] = "Cut slice preview",
        ["tint.jumble.contact_class.1"] = "Contact class 1",
        ["tint.jumble.contact_class.2"] = "Contact class 2",
        ["tint.jumble.contact_class.3"] = "Contact class 3",
        ["tint.jumble.contact_class.4"] = "Contact class 4",
        ["tint.jumble.contact_class.5"] = "Contact class 5",
        ["tint.jumble.contact_class.6"] = "Contact class 6",
        ["tint.jumble.contact_class.overflow"] = "Contact class overflow",
        ["tint.jumble.height.2"] = "Height ramp step 2",
        ["tint.jumble.height.4"] = "Height ramp step 4",
        ["tint.jumble.height.6"] = "Height ramp step 6",
        ["tint.jumble.height.above"] = "Height ramp above 6",
        ["material.exposed_face"] = "Exposed face",
        ["material.exposed_face.tinted"] = "Tinted exposed face",
        ["state.exposed_face.unavailable"] = "Unavailable exposed face",
        ["arrow.state"] = "State arrow",
        ["arrow.operation"] = "Operation arrow",
        ["orientation.glyph.trivial"] = "Orientation sign: trivial",
        ["orientation.glyph.c2"] = "Orientation sign: C2",
        ["orientation.glyph.c5"] = "Orientation sign: C5",
        ["orientation.glyph.d5"] = "Orientation sign: D5",
        ["orientation.glyph.a5"] = "Orientation sign: A5",
        ["set.kind.query"] = "Set kind: query",
        ["set.kind.piece"] = "Set kind: piece",
        ["set.kind.position"] = "Set kind: position",
        ["block.mark.attained"] = "Block mark: attained",
        ["block.mark.protected"] = "Block mark: locked",
        ["block.mark.selected"] = "Block mark: selected",
        ["block.outline.home"] = "Block outline: Home",
        ["block.outline.referenced"] = "Block outline: referenced",
    };

    public static string RoleName(string role, DesignSystem? system = null)
    {
        if (RoleNames.TryGetValue(role, out string? plain)) return plain;
        string words = string.Join(" ", role.Split(new[] { '.', '_' }, StringSplitOptions.RemoveEmptyEntries).Select(word => word switch
        {
            "draft" => "step row",
            "direct" => "single turn",
            "phase" => "part",
            "protected" => "locked",
            "protect" => "lock",
            "prepare" => "setup",
            "core" => "main",
            "cleanup" => "return",
            _ => word,
        }));
        return words.Length == 0 ? "Colour" : char.ToUpperInvariant(words[0]) + words[1..];
    }

    public static string StyleTitle(string styleId) =>
        string.IsNullOrEmpty(styleId) ? "Plain" : string.Join(" ", styleId.Split('-', StringSplitOptions.RemoveEmptyEntries).Select(Title));

    public static string SwapPartTitle(string part) => part switch
    {
        "icons" => "Signs",
        "sounds" => "Sounds",
        "plans" => "Floor plans",
        "letter" => "Lettering",
        _ => Title(part.Replace('.', ' ').Replace('_', ' ')),
    };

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
    public static IReadOnlyList<Setting> Of(Appearance look, KeySettings? keys = null, bool tuning = false, string? startTheme = null, Func<string, bool>? thisRun = null, bool plainNames = false)
    {
        var all = new List<Setting>();
        ThemeFamily family = look.Family, first = look.Themes.FirstOrDefault(t => t.Id == startTheme) ?? look.Themes[0];
        void Add(string id, string area, string label, string panel, string control, string value, string usual, string explanation = "") =>
            all.Add(new Setting(id, area, label, panel, control, value, usual, thisRun?.Invoke(id) == true, explanation));
        Add("appearance.theme", AppearanceArea, "Theme", AppearancePanel, ChoiceControl("Theme"), family.Name, first.Name, "Colour family of the window.");
        Add("appearance.density", AppearanceArea, "Density", AppearancePanel, ChoiceControl("Density"), Title(look.Density), Title(look.System.ShippedDensity), "Spacing of bars, rows and controls.");
        Add("appearance.scale", AppearanceArea, "Display scale", AppearancePanel, "ScaleSlider", Scale(look.DisplayScale), Scale(1), "Size of the letters and controls across the window.");
        Add("appearance.contrast", AppearanceArea, "High contrast", AppearancePanel, "HighContrast", OnOff(look.HighContrast), OnOff(false), "Stronger ink and border contrast across every panel.");
        Add("appearance.character", AppearanceArea, "Comparison character", AppearancePanel, "OtherCharacter", OnOff(look.OtherCharacter), OnOff(false), "Draws this theme family with the other character's tone or lines.");
        Add("appearance.scene", AppearanceArea, "Scene look", AppearancePanel, ChoiceControl("Scene look"), Title(look.SceneLook), Title(ThemeFamily.SceneLooks[0]), "Lighting look of the puzzle views.");
        Add("appearance.rewards", AppearanceArea, "Rewards", AppearancePanel, RewardsControl, OnOff(look.Rewards), OnOff(true), "Draws small marks when an occasion is reached; off hides the drawing only.");
        foreach (var (occasion, label) in Occasions.Each) Add("appearance.rewards." + occasion, AppearanceArea, "Rewards: " + label.ToLowerInvariant(), AppearancePanel, MarkControl(occasion), OnOff(look.MarkOn(occasion)), OnOff(true), "Small mark for this completion occasion; the history keeps its entry.");
        Add("appearance.buttons", AppearanceArea, "Buttons beside a piece", AppearancePanel, ButtonsControl, OnOff(look.PieceButtons), OnOff(true), "Shows action buttons beside the selected piece in a view.");
        Add("appearance.signs", AppearanceArea, Chrome.EdgeSigns.Setting, AppearancePanel, SignsControl, OnOff(look.EdgeSigns), OnOff(true), "Shows edge arrows for marked pieces that the view does not show.");
        Add("appearance.checklist", AppearanceArea, CheckListLabel, AppearancePanel, ChoiceControl(CheckListLabel), Chrome.CheckList.Words(look.CheckList), Chrome.CheckList.Words(CheckListOpens.Long), "When the check list opens before a commit.");
        Add("motion.reduced", MotionArea, "Reduced motion", AppearancePanel, "ReducedMotion", OnOff(look.ReducedMotion), OnOff(false), "Every motion shows its static equivalent at once.");
        Add("motion.movements", MotionArea, MovementWords.Setting, AppearancePanel, ChoiceControl(MovementWords.Setting), MovementWords.Of(look.Movements), MovementWords.Of(Movements.Quiet), "How much moves: quiet while solving, full everywhere, or none.");
        if (keys != null) all.AddRange(OfKeys(keys));
        foreach (string id in ThemeFamily.KnobIds)
        {
            Knob knob = family.Knobs[id];
            Add("tuning.knob." + id, TuningArea, Title(id), tuning ? Tuning.PanelId : AppearancePanel, tuning ? "TuningKnob_" + id : id + "Knob", KnobText(knob, look.Knob(id)), KnobText(knob, knob.Default), "Fine tuning knob for this colour family.");
        }
        if (tuning)
            foreach (string role in family.Roles.Keys)
            {
                string label = plainNames ? "Colour: " + RoleName(role, look.System) : "Colour of " + role;
                Add("tuning.role." + role, TuningArea, label, Tuning.PanelId, RoleControl(role), look.Overrides.TryGetValue(role, out Oklch c) ? RoleText(c) : "shipped", "shipped", "Custom colour for " + RoleName(role, look.System).ToLowerInvariant() + ".");
            }
        return all;
    }

    // Complete list of settings for the unified Settings page (P11.1 to P11.9).
    public static IReadOnlyList<Setting> OfPage(Appearance look, WindowSettings? window = null, KeySettings? keys = null,
        string? styleId = null, IReadOnlyDictionary<string, IReadOnlyList<string>>? offeredSwaps = null,
        bool? handOver = null, bool showAllParts = false, bool rerun = true, string? startTheme = null, Func<string, bool>? thisRun = null)
    {
        var all = new List<Setting>();
        string activeStyle = string.IsNullOrEmpty(styleId) ? (window?.StyleId is { Length: > 0 } saved ? saved : PlainStyle.Id) : styleId;
        void Put(string id, string area, string label, string value, string usual, string explanation, bool runOnly = false) =>
            all.Add(new Setting(id, area, label, SettingsPanel, "Setting_" + id.Replace('.', '_'), value, usual, runOnly, explanation));

        // Style & look effects (P11.4, JOINT-LOOK.16 & .17)
        Put(StyleSettingId, StyleArea, "Style", StyleTitle(activeStyle), StyleTitle(PlainStyle.Id), "Whole visual style of the window.");
        foreach (string kind in Appearance.EffectIds)
        {
            int pct = look.Effect(activeStyle, kind);
            string label = Title(kind);
            Put(EffectPrefix + kind, StyleArea, label, pct.ToString(CultureInfo.InvariantCulture) + "%", Appearance.EffectDefault.ToString(CultureInfo.InvariantCulture) + "%",
                $"{label} strength for {StyleTitle(activeStyle)} from 0% to 150%, kept for this style alone.");
        }
        if (offeredSwaps != null)
        {
            foreach (var (part, choices) in offeredSwaps.OrderBy(pair => pair.Key, StringComparer.Ordinal))
            {
                if (choices.Count == 0) continue;
                string? chosen = look.Swap(activeStyle, part);
                string shown = chosen == null || !choices.Contains(chosen) ? "Own" : StyleTitle(chosen);
                Put(SwapPrefix + part, StyleArea, "Swap " + SwapPartTitle(part).ToLowerInvariant(), shown, "Own",
                    $"Uses {SwapPartTitle(part).ToLowerInvariant()} from another style offered by {StyleTitle(activeStyle)}.");
            }
        }

        // Appearance, Motion, Keys, and Tuning settings from SettingsList.Of (always with plain human names, P11.8)
        all.AddRange(Of(look, keys, tuning: true, startTheme: startTheme, thisRun: thisRun, plainNames: true));

        // Button names (was in AppearancePanel)
        string namesMode = ButtonNames.ModeLabels[Array.IndexOf(ButtonNames.Modes, ButtonNames.Word(look.ButtonNames.Mode))];
        Put(NamesSettingId, AppearanceArea, "Names of buttons", namesMode, ButtonNames.ModeLabels[0], "Short names under icon buttons until used five times, always, or never.");

        // P11.4 Solving & Window settings
        string rerunValue = window?.RerunPaused == true ? "paused" : OnOff(rerun);
        Put(RerunSettingId, SolvingArea, "Re-run notebook cells", rerunValue, OnOff(true), "Runs notebook cells again after an edit, with a pause switch for all cells.");
        string handOverValue = handOver == null ? "open a solve" : OnOff(handOver.Value);
        Put(HandOverSettingId, SolvingArea, "Hand-over sheet", handOverValue, OnOff(true), "Shows the hand-over sheet after a finished orbit in the open solve.");
        int cap = window?.PinnedCap ?? PiecePages.DefaultCap;
        Put(PinnedCapSettingId, SolvingArea, "Pinned piece pages", cap.ToString(CultureInfo.InvariantCulture), PiecePages.DefaultCap.ToString(CultureInfo.InvariantCulture), "How many piece pages may be pinned at once, from 1 to 8.");
        Put(ShowAllPartsSettingId, SolvingArea, "Show all parts", OnOff(showAllParts), OnOff(false), "Shows every part of the window from the start instead of waiting for its first use.");
        string secondPlace = string.IsNullOrWhiteSpace(window?.SecondWindowPlace) ? None : window!.SecondWindowPlace!;
        Put(SecondPlaceSettingId, SolvingArea, "Place of the second window", secondPlace, None, "Remembered position of the second window, with Forget it to clear it.");

        // Review
        bool summary = window?.ReviewSummary ?? true;
        Put(SummarySetting, ReviewArea, "Summary first", OnOff(summary), OnOff(true), "Reads a log file's summary first when opened in Review.");
        return all;
    }

    // P11.5: Sound settings kept separate from SettingsList.Of(look) so K2SettingsTests' existing palette check stays untouched.
    public static IReadOnlyList<Setting> OfSounds(SoundChoice choice, IReadOnlyList<SoundCueInfo> cues)
    {
        var all = new List<Setting>();
        void Put(string id, string label, string value, string usual, string explanation) =>
            all.Add(new Setting(id, SoundArea, label, SettingsPanel, "Setting_" + id.Replace('.', '_'), value, usual, false, explanation));
        Put(SoundAllId, "Sound", OnOff(!choice.Muted), OnOff(true), "Turns all window sounds on or off.");
        Put(SoundLevelId, "Sound level", choice.Level?.ToString(CultureInfo.InvariantCulture) ?? "as shipped", "as shipped", "Loudness of window sounds from 0 to 10.");
        foreach (SoundCueInfo cue in cues)
        {
            bool on = choice.Cues.TryGetValue(cue.Cue, out bool set) ? set : cue.DefaultOn;
            Put(SoundCuePrefix + cue.Cue, cue.Name, OnOff(on), OnOff(cue.DefaultOn), cue.Explanation);
        }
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
        return Every().Where(one => (area == null || one.Area == area) && WordSearch.Has(words, one.Text, one.Detail, one.Area, one.Id, one.Setting?.Explanation, one.Setting?.Words)).ToArray();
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

// P11.3: "Hold to see the old look" on any look setting. While held, draws the default value of that setting
// using a detached copy of Appearance; on release or window focus loss, redraws the live Appearance. Nothing is ever written.
public sealed class LookHold
{
    public const string Label = "Hold to see the old look";
    private readonly Appearance live;
    private readonly string? startTheme;
    private readonly Func<string> styleId;
    private readonly Action<Appearance>? draw;

    public LookHold(Appearance live, string? startTheme = null, string? styleId = null, Action<Appearance>? draw = null)
        : this(live, startTheme, () => styleId ?? PlainStyle.Id, draw) { }

    public LookHold(Appearance live, string? startTheme, Func<string> styleId, Action<Appearance>? draw)
    {
        this.live = live;
        this.startTheme = startTheme;
        this.styleId = styleId;
        this.draw = draw;
    }

    public bool Active { get; private set; }
    public string? HeldId { get; private set; }
    public Appearance? PreviewLook { get; private set; }
    public event Action? Changed;

    public static bool IsLookSetting(string id) =>
        id.StartsWith("appearance.", StringComparison.Ordinal) && id != SettingsList.NamesSettingId
        || id.StartsWith("tuning.", StringComparison.Ordinal)
        || id.StartsWith("style.", StringComparison.Ordinal)
        || id is "motion.reduced" or "motion.movements";

    public void Begin(string id)
    {
        if (!IsLookSetting(id)) return;
        Appearance temp = Appearance.Parse(live.Store(), live.System, live.Themes);
        temp.SetSystemScale(live.SystemScale);
        SettingsList.SetBack(temp, id, startTheme, styleId());
        Active = true;
        HeldId = id;
        PreviewLook = temp;
        draw?.Invoke(temp);
        Safe.Raise(Changed);
    }

    public void End()
    {
        if (!Active) return;
        Active = false;
        HeldId = null;
        PreviewLook = null;
        draw?.Invoke(live);
        Safe.Raise(Changed);
    }

    public void FocusLost() => End();
}

// P11.4: window-level settings that live outside Appearance (review.summary, pinned pages cap, second window place,
// pause-all-cells for write.rerun, chosen style id), persisted in settings.json.
public sealed class WindowSettings
{
    public const int MinPinnedCap = 1, MaxPinnedCap = 8;
    public static readonly IReadOnlyList<(string Id, string Label, double Scale)> TypeScalePresets = Array.AsReadOnly(new (string, string, double)[]
    {
        ("85%", "85%", 0.85), ("100%", "100%", 1.00), ("115%", "115%", 1.15), ("125%", "125%", 1.25), ("140%", "140%", 1.40),
    });

    private string styleId = PlainStyle.Id;
    private bool reviewSummary = true;
    private bool rerunPaused;
    private int pinnedCap = PiecePages.DefaultCap;
    private string? secondWindowPlace;

    public event Action? Changed;

    public string StyleId { get => styleId; set { string next = string.IsNullOrWhiteSpace(value) ? PlainStyle.Id : value.Trim(); if (styleId == next) return; styleId = next; Safe.Raise(Changed); } }
    public bool ReviewSummary { get => reviewSummary; set { if (reviewSummary == value) return; reviewSummary = value; Safe.Raise(Changed); } }
    public bool RerunPaused { get => rerunPaused; set { if (rerunPaused == value) return; rerunPaused = value; Safe.Raise(Changed); } }
    public int PinnedCap => pinnedCap;
    public string? SecondWindowPlace => secondWindowPlace;

    public void SetPinnedCap(int cap)
    {
        if (cap < MinPinnedCap || cap > MaxPinnedCap) throw J.Error("pinned_cap", "outside 1..8");
        if (pinnedCap == cap) return;
        pinnedCap = cap;
        Safe.Raise(Changed);
    }

    public void SetSecondWindowPlace(string? place)
    {
        string? next = string.IsNullOrWhiteSpace(place) ? null : place.Trim();
        if (secondWindowPlace == next) return;
        secondWindowPlace = next;
        Safe.Raise(Changed);
    }

    public void ForgetSecondWindowPlace() => SetSecondWindowPlace(null);

    public static double? ParseTypeScale(string? text)
    {
        if (string.IsNullOrWhiteSpace(text)) return null;
        string s = text.Trim().ToLowerInvariant();
        if (s is "small") return 0.85;
        if (s is "default" or "normal") return 1.0;
        if (s is "large") return 1.15;
        if (s is "larger") return 1.25;
        if (s is "largest") return 1.40;
        if (s.EndsWith('%') && double.TryParse(s[..^1], NumberStyles.Float, CultureInfo.InvariantCulture, out double pct))
        {
            double scaled = pct / 100.0;
            return scaled is >= 0.75 and <= 2.0 ? Math.Round(scaled, 2) : null;
        }
        if (s.EndsWith('x')) s = s[..^1];
        return double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out double v) && v is >= 0.75 and <= 2.0 ? Math.Round(v, 2) : null;
    }

    public static Movements? ParseMotionPreset(string? text)
    {
        if (string.IsNullOrWhiteSpace(text)) return null;
        return text.Trim().ToLowerInvariant() switch
        {
            "quiet" or "calm" or "solving" => Movements.Quiet,
            "full" or "all" => Movements.Full,
            "none" or "reduced" or "off" => Movements.None,
            _ => null,
        };
    }
}

// P11.6: room and stored-arrangement miniatures for Settings, sharing LayoutPreviews.Boxes with LayoutPreviewSheet.
public sealed record SettingsLayoutItem(string Id, string Name, bool IsRoom, IReadOnlyList<LayoutBox> Boxes);

public static class SettingsLayouts
{
    public static IReadOnlyList<SettingsLayoutItem> All(WorkspaceSet workspaces, LayoutKeeps? keeps, FrameModel template)
    {
        var list = new List<SettingsLayoutItem>();
        IReadOnlyList<LayoutBox> BoxesFor(string arrangement)
        {
            FrameModel probe = LayoutPreviews.CopyOf(template);
            probe.Apply(arrangement);
            return LayoutPreviews.Boxes(probe);
        }
        foreach (Room room in Rooms.All)
        {
            string id = Rooms.Id(room);
            if (!workspaces.Stored.TryGetValue(id, out string? stored)) continue;
            string arrangement = keeps?.Working(id) ?? stored;
            list.Add(new SettingsLayoutItem(id, Rooms.Name(room), true, BoxesFor(arrangement)));
        }
        foreach (string id in workspaces.Order)
        {
            if (Rooms.Of(id) != null) continue;
            string arrangement = keeps?.Working(id) ?? workspaces.Stored[id];
            string name = workspaces.Names.GetValueOrDefault(id, id);
            list.Add(new SettingsLayoutItem(id, name, false, BoxesFor(arrangement)));
        }
        if (keeps != null)
        {
            foreach (string id in keeps.Alone(workspaces))
            {
                string? stored = keeps.Working(id) ?? keeps.Stored(id);
                if (stored == null) continue;
                list.Add(new SettingsLayoutItem(id, keeps.Name(id) ?? id, false, BoxesFor(stored)));
            }
        }
        return list;
    }
}
