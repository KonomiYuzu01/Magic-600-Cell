using System;
using System.Linq;

namespace Magic600.Chrome;

// The one thing of the settings that changes a value: a press that sets one of them back. The list itself (Settings.cs) only reads.
public static partial class SettingsList
{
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
}
