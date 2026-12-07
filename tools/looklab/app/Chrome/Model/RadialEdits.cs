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

    // A18: the row with the radial alone opens that menu's editor. The radial it names, or null when the argument is
    // not one word; `why` says when that word names no radial of the keymap.
    public static string? Opens(Keymap keys, string? argument, out string? why)
    {
        why = null;
        string[] words = (argument ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words.Length != 1) return null;
        if (!keys.Radials.ContainsKey(words[0])) why = "no radial menu is named " + words[0];
        return words[0];
    }
}

// ADR-D03.49 (A18; T5-Q6 (2)): the radial drag editor's model. The radial is drawn open; an entry is dragged to
// another entry's place or out of the ring, and a row is dragged in. Every drag has a keyboard twin on the selected
// entry: move left, move right, take out; a row is added from the list. Each gesture is one radial.edit argument, which
// the host runs as one layout-history step; nothing here edits a menu.
public sealed class RadialEditorModel
{
    private readonly Func<Keymap> keys;
    public string Radial { get; }
    // The selected entry, from 0; -1 when the menu is gone.
    public int Selected { get; private set; }

    public RadialEditorModel(string radial, Func<Keymap> keys) { Radial = radial; this.keys = keys; Select(0); }

    public RadialMenu? Menu => keys().Radials.TryGetValue(Radial, out RadialMenu? menu) ? menu : null;
    private int Count => Menu?.Entries.Count ?? 0;

    public void Select(int entry) => Selected = Count == 0 ? -1 : Math.Clamp(entry, 0, Count - 1);

    // The keyboard twins. Each is the argument to run, or null where there is nothing to do.
    public string? Left() => Selected > 0 ? RadialEdits.Move(Radial, Selected + 1, Selected) : null;
    public string? Right() => Selected >= 0 && Selected < Count - 1 ? RadialEdits.Move(Radial, Selected + 1, Selected + 2) : null;
    public string? Out() => Selected >= 0 ? RadialEdits.Remove(Radial, Selected + 1) : null;
    public string In(string command, string? argument) => RadialEdits.Add(Radial, command, argument);

    // An entry released at (dx, dy) from the hub: beyond the ring's reach it leaves the menu; on another entry's
    // direction it takes that place; in the hub, or on its own place, nothing.
    public string? DropEntry(int entry, double dx, double dy, IReadOnlyList<(double X, double Y)> directions, double dead, double reach)
    {
        if (entry < 0 || entry >= Count) return null;
        if (Math.Sqrt(dx * dx + dy * dy) > reach) return RadialEdits.Remove(Radial, entry + 1);
        int at = RadialHold.Pointed(dx, dy, directions, dead);
        return at < 0 || at == entry ? null : RadialEdits.Move(Radial, entry + 1, at + 1);
    }

    // A row released at (dx, dy) from the hub: within the ring's reach it joins the menu.
    public string? DropRow(string command, string? argument, double dx, double dy, double reach) =>
        Math.Sqrt(dx * dx + dy * dy) <= reach ? In(command, argument) : null;

    // After the host ran an edit: the selection follows the entry that moved, goes to the one that was added, and
    // stays in the menu after one left.
    public void After(string argument)
    {
        string[] words = argument.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words.Length >= 4 && words[1] == "move" && int.TryParse(words[3], NumberStyles.None, CultureInfo.InvariantCulture, out int place)) Select(place - 1);
        else if (words.Length >= 3 && words[1] == "add") Select(Count - 1);
        else Select(Selected);
    }
}
