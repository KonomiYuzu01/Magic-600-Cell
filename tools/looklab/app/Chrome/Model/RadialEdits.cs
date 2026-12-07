using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.49 (A17; T5-Q6): radial.edit, the command table's row, edits one radial menu of the keymap. An entry is a
// command with its argument and behaves exactly like its palette row (ADR-D01.20). The edit is a design-profile change:
// the host makes it one layout-history step (ADR-D01.14), and the keymap file carries the edited menu.
//
// The argument is the radial and one edit:
//   <radial> add <command> [argument]    the row joins the menu, last
//   <radial> remove <entry>              entries count from 1
//   <radial> move <entry> <place>        the entry takes that place, and the others close up
// A menu keeps the keymap's two to eight entries. Nothing here changes a keymap: Apply returns the edited menu.
public static class RadialEdits
{
    public const string Row = "radial.edit", Step = "Radial menu";
    public const int Least = 2, Most = 8;
    public const string Usage = "it needs a radial menu and an edit, such as radial.view add view.reset";
    public const string Bounds = "a radial menu holds two to eight entries";
    public const string NoStore = "radial menus are edited where sample data keeps the keys";

    public static string Add(string radial, string command, string? argument) => radial + " add " + command + (argument == null ? "" : " " + argument);
    public static string Remove(string radial, int entry) => radial + " remove " + entry.ToString(CultureInfo.InvariantCulture);
    public static string Move(string radial, int entry, int place) =>
        radial + " move " + entry.ToString(CultureInfo.InvariantCulture) + " " + place.ToString(CultureInfo.InvariantCulture);

    public static string LabelOf(CommandRegistry registry, RadialEntry entry) => entry.Label ?? registry.Commands[entry.Command].Label;

    // The edit an argument asks for on these keys. Returns null with the edited menu and what to say, or why not.
    public static string? Apply(Keymap keys, CommandRegistry registry, string? argument, out RadialMenu? edited, out string said)
    {
        edited = null; said = "";
        string[] words = (argument ?? "").Split(' ', 3, StringSplitOptions.RemoveEmptyEntries);
        if (words.Length < 3) return Usage;
        if (!keys.Radials.TryGetValue(words[0], out RadialMenu? menu)) return "no radial menu is named " + words[0];
        var entries = menu.Entries.ToList();
        switch (words[1])
        {
            case "add":
            {
                string[] row = words[2].Split(' ', 2, StringSplitOptions.RemoveEmptyEntries);
                string? with = row.Length > 1 ? row[1].Trim() : null;
                if (!registry.Commands.TryGetValue(row[0], out ChromeCommand? command)) return "no command is named " + row[0];
                if (row[0] == menu.Id) return "a radial menu does not hold itself";
                if (with != null && (with.Contains('|') || with.Contains('\n'))) return "an entry's argument holds no | and no line break";
                if (entries.Any(entry => entry.Command == row[0] && entry.Argument == with)) return menu.Label + " already holds that entry";
                if (entries.Count >= Most) return Bounds;
                var added = new RadialEntry(row[0], with, with == null ? null : command.Label + ": " + with);
                entries.Add(added);
                said = $"{menu.Label}: added {LabelOf(registry, added)} ({entries.Count} entries)";
                break;
            }
            case "remove":
            {
                if (!Place(words[2], out int at)) return Usage;
                if (at < 1 || at > entries.Count) return $"{menu.Label} has no entry {at}";
                if (entries.Count <= Least) return Bounds;
                RadialEntry removed = entries[at - 1];
                entries.RemoveAt(at - 1);
                said = $"{menu.Label}: removed {LabelOf(registry, removed)} ({entries.Count} entries)";
                break;
            }
            case "move":
            {
                string[] places = words[2].Split(' ', StringSplitOptions.RemoveEmptyEntries);
                if (places.Length != 2 || !Place(places[0], out int from) || !Place(places[1], out int to)) return Usage;
                if (from < 1 || from > entries.Count) return $"{menu.Label} has no entry {from}";
                if (to < 1 || to > entries.Count) return $"{menu.Label} has no place {to}";
                if (from == to) return $"entry {from} is already there";
                RadialEntry moved = entries[from - 1];
                entries.RemoveAt(from - 1); entries.Insert(to - 1, moved);
                said = $"{menu.Label}: {LabelOf(registry, moved)} moved to place {to}";
                break;
            }
            default: return Usage;
        }
        edited = menu with { Entries = entries.AsReadOnly() };
        return null;
    }

    private static bool Place(string text, out int place) => int.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out place);
}
