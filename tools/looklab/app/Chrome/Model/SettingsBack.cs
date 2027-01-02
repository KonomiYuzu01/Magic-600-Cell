using System;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The one thing of the settings that changes a value: a press that sets one of them back, or edits a look setting
// from the Settings page without exposing mark switches outside this file. The list itself (Settings.cs) only reads.
public static partial class SettingsList
{
    /// <summary>Sets one setting of the look back to its default, and nothing else. False: it is not the look's, so its own part does it.</summary>
    public static bool SetBack(Appearance look, string id, string? startTheme = null, string? styleId = null)
    {
        const string marks = "appearance.rewards.", knob = "tuning.knob.", role = "tuning.role.";
        string activeStyle = string.IsNullOrEmpty(styleId) ? PlainStyle.Id : styleId;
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
            case NamesSettingId: look.ButtonNames.SetMode(ButtonNames.Modes[0]); return true;
            case "motion.reduced": look.ReducedMotion = false; return true;
            // The two are one state: "none" is reduced motion, so the usual amount of movement ends it.
            case "motion.movements": look.Movements = Movements.Quiet; return true;
            case SoundAllId: look.Sound.Muted = false; return true;
            case SoundLevelId: look.Sound.Level = null; return true;
        }
        if (id.StartsWith(marks, StringComparison.Ordinal) && Occasions.Each.Any(one => one.Id == id[marks.Length..])) { look.SetMark(id[marks.Length..], true); return true; }
        if (id.StartsWith(knob, StringComparison.Ordinal) && look.Family.Knobs.TryGetValue(id[knob.Length..], out Knob? set)) { look.SetKnob(id[knob.Length..], set.Default); return true; }
        if (id.StartsWith(role, StringComparison.Ordinal) && look.Family.Roles.ContainsKey(id[role.Length..])) { look.ResetOverride(id[role.Length..]); return true; }
        if (id.StartsWith(EffectPrefix, StringComparison.Ordinal) && Appearance.EffectIds.Contains(id[EffectPrefix.Length..])) { look.ResetEffect(activeStyle, id[EffectPrefix.Length..]); return true; }
        if (id.StartsWith(SwapPrefix, StringComparison.Ordinal)) { look.SetSwap(activeStyle, id[SwapPrefix.Length..], null); return true; }
        if (id.StartsWith(SoundCuePrefix, StringComparison.Ordinal) && SoundChoice.IsCue(id[SoundCuePrefix.Length..]))
        {
            string cue = id[SoundCuePrefix.Length..];
            bool usual = SoundHear.DefaultCues.FirstOrDefault(c => c.Cue == cue)?.DefaultOn ?? false;
            look.Sound.Set(cue, usual);
            return true;
        }
        return false;
    }

    /// <summary>Applies a single switch setting on Appearance by setting id, returning whether it belonged to Appearance.</summary>
    public static bool SetSwitch(Appearance look, string id, bool on)
    {
        const string marks = "appearance.rewards.";
        switch (id)
        {
            case "appearance.contrast": look.HighContrast = on; return true;
            case "appearance.character": look.OtherCharacter = on; return true;
            case "appearance.rewards": look.Rewards = on; return true;
            case "appearance.buttons": look.PieceButtons = on; return true;
            case "appearance.signs": look.EdgeSigns = on; return true;
            case "motion.reduced": look.ReducedMotion = on; return true;
            case SoundAllId: look.Sound.Muted = !on; return true;
        }
        if (id.StartsWith(marks, StringComparison.Ordinal) && Occasions.Each.Any(one => one.Id == id[marks.Length..])) { look.SetMark(id[marks.Length..], on); return true; }
        if (id.StartsWith(SoundCuePrefix, StringComparison.Ordinal) && SoundChoice.IsCue(id[SoundCuePrefix.Length..])) { look.Sound.Set(id[SoundCuePrefix.Length..], on); return true; }
        return false;
    }

    /// <summary>Reads a switch setting on Appearance by setting id, or null if not a switch of Appearance.</summary>
    public static bool? GetSwitch(Appearance look, string id)
    {
        const string marks = "appearance.rewards.";
        switch (id)
        {
            case "appearance.contrast": return look.HighContrast;
            case "appearance.character": return look.OtherCharacter;
            case "appearance.rewards": return look.Rewards;
            case "appearance.buttons": return look.PieceButtons;
            case "appearance.signs": return look.EdgeSigns;
            case "motion.reduced": return look.ReducedMotion;
            case SoundAllId: return !look.Sound.Muted;
        }
        if (id.StartsWith(marks, StringComparison.Ordinal) && Occasions.Each.Any(one => one.Id == id[marks.Length..])) return look.MarkOn(id[marks.Length..]);
        if (id.StartsWith(SoundCuePrefix, StringComparison.Ordinal) && SoundChoice.IsCue(id[SoundCuePrefix.Length..]))
        {
            string cue = id[SoundCuePrefix.Length..];
            return look.Sound.Cues.TryGetValue(cue, out bool set) ? set : SoundHear.DefaultCues.FirstOrDefault(c => c.Cue == cue)?.DefaultOn ?? false;
        }
        return null;
    }

    /// <summary>Whether an occasion mark switch should be disabled because all small marks are off.</summary>
    public static bool SwitchDisabled(Appearance look, string id) =>
        id.StartsWith("appearance.rewards.", StringComparison.Ordinal) && !look.Rewards;
}
