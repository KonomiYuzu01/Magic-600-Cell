using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 A20 (ADR-D01.2; D03-P-02): theme.select by a family's id. The table's row takes an optional family. With
// a family's id it selects that family, so a script or a key can load a theme by its name. With none, or with the
// key map's "next", it steps to the family after the one in use, as it always did. "preset.next" is the step
// through the six presets, which the host carries.
public static class ThemeRows
{
    public const string Row = "theme.select", Next = "next", NextPreset = "preset.next";

    public static bool Names(IReadOnlyList<string> families, string? argument) => argument != null && families.Contains(argument);

    /// <summary>Why the row cannot take this argument, or null.</summary>
    public static string? Reason(IReadOnlyList<string> families, string? argument) =>
        argument is null or Next or NextPreset || Names(families, argument) ? null
        : $"no theme family is named {argument}; the families are {string.Join(", ", families)}";

    /// <summary>The family the row selects: the one named, else the one after the family in use.</summary>
    public static string Family(IReadOnlyList<string> families, string inUse, string? argument)
    {
        if (Names(families, argument)) return argument!;
        int at = -1;
        for (int i = 0; i < families.Count; i++) if (families[i] == inUse) at = i;
        return families[(at + 1) % families.Count];
    }
}
