using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// How much of a command row's face a control shows (K2 hooks): icon alone, icon and short name, or icon and label.
public enum FaceStep { Quiet, Named, Full }

// One table entry from command-labels.json's "faces" map.
public sealed record FaceEntry(string? Icon, string? Short);

// What a control shows for its command row at one FaceStep.
public readonly record struct RowFace(string? Icon, string? Text);

// Command row faces from command-labels.json ("faces"): row (or row@place) to optional icon id and <=12-char short name.
public sealed class RowFaces
{
    public const int MaxShort = 12;
    public static RowFaces Empty { get; } = new(new Dictionary<string, FaceEntry>(StringComparer.Ordinal), null);

    private readonly IReadOnlyDictionary<string, FaceEntry> entries;
    private readonly CommandRegistry? registry;
    public IReadOnlyDictionary<string, FaceEntry> Entries => entries;

    private RowFaces(IReadOnlyDictionary<string, FaceEntry> entries, CommandRegistry? registry)
    {
        this.entries = entries;
        this.registry = registry;
    }

    public static (string Row, string? Place) Split(string key)
    {
        int at = key.IndexOf('@');
        if (at < 0) return string.IsNullOrWhiteSpace(key) ? throw J.Error("faces", "empty row key") : (key, null);
        string row = key.Substring(0, at), place = key.Substring(at + 1);
        if (string.IsNullOrWhiteSpace(row) || string.IsNullOrWhiteSpace(place) || place.Contains('@'))
            throw J.Error(key, "expected row or row@place");
        return (row, place);
    }

    public static RowFaces Parse(string text, CommandRegistry? registry = null, IconSet? icons = null, IReadOnlyCollection<string>? knownRows = null)
    {
        using JsonDocument d = J.Parse(text);
        var map = new Dictionary<string, FaceEntry>(StringComparer.Ordinal);
        if (d.RootElement.TryGetProperty("faces", out JsonElement faces))
        {
            foreach (JsonProperty entry in J.Map(faces, "faces"))
            {
                (string row, _) = Split(entry.Name);
                if (knownRows != null && !knownRows.Contains(row, StringComparer.Ordinal)) throw J.Error(entry.Name, "a face for an unknown command");
                if (entry.Value.ValueKind != JsonValueKind.Object) throw J.Error(entry.Name, "expected an object");
                string? icon = null, shortName = null;
                foreach (JsonProperty field in entry.Value.EnumerateObject())
                {
                    if (field.Name == "icon") icon = J.String(field.Value, entry.Name + ".icon");
                    else if (field.Name == "short") shortName = J.String(field.Value, entry.Name + ".short");
                    else throw J.Error(entry.Name, "unknown face key " + field.Name);
                }
                if (shortName != null && shortName.Length > MaxShort) throw J.Error(entry.Name, $"short name exceeds {MaxShort} characters");
                if (icon != null && icons != null && !icons.Icons.ContainsKey(icon)) throw J.Error(entry.Name, "unknown icon " + icon);
                map[entry.Name] = new FaceEntry(icon, shortName);
            }
        }
        return new RowFaces(map, registry);
    }

    public void Validate(IconSet icons, IReadOnlyCollection<string> knownRows)
    {
        foreach (var (key, entry) in entries)
        {
            (string row, _) = Split(key);
            if (!knownRows.Contains(row, StringComparer.Ordinal)) throw J.Error(key, "a face for an unknown command");
            if (entry.Icon != null && !icons.Icons.ContainsKey(entry.Icon)) throw J.Error(key, "unknown icon " + entry.Icon);
            if (entry.Short != null && (entry.Short.Length == 0 || entry.Short.Length > MaxShort))
                throw J.Error(key, $"short name exceeds {MaxShort} characters");
        }
    }

    // One function for a row's face at one step: quiet (icon alone), named (icon and short), full (icon and label).
    // A row without an icon falls back to its short name, then to its label.
    public RowFace Face(string row, FaceStep step, string? place = null)
    {
        FaceEntry? entry = (place != null && entries.TryGetValue(row + "@" + place, out FaceEntry? placed))
            ? placed
            : entries.TryGetValue(row, out FaceEntry? own) ? own : null;
        string label = registry != null && registry.Commands.TryGetValue(row, out ChromeCommand? command) ? command.Label : row;
        string? icon = entry?.Icon;
        string? shortName = entry?.Short;
        return step switch
        {
            FaceStep.Quiet => icon != null ? new RowFace(icon, null) : new RowFace(null, shortName ?? label),
            FaceStep.Named => new RowFace(icon, shortName ?? label),
            _ => new RowFace(icon, label),
        };
    }

    // The short name of a row's button, or null where the table has none.
    public string? WordOf(string row, string? place = null) => entries.GetValueOrDefault(KeyOf(row, place))?.Short;

    public string KeyOf(string row, string? place = null) =>
        place != null && entries.ContainsKey(row + "@" + place) ? row + "@" + place : row;
}

// Q3.1: when icon buttons show their short name below the icon ("until I know them", "always", "never").
public enum ButtonNameMode { UntilKnown, Always, Never }

// Q3.1: one rule for icon button short names and orbit rail helper words.
// Named until a row has been used KnownAfter (5) times by click or key, then Quiet.
// Counts are bounded (each capped at KnownAfter, at most MaxEntries keys) and kept in OwnSettings.
public sealed class ButtonNames
{
    public const int KnownAfter = 5, MaxEntries = 256, MaxKeyLength = 80;
    public static readonly string[] Modes = { "until", "always", "never" };
    public static readonly string[] ModeLabels = { "until I know them", "always", "never" };

    private readonly SortedDictionary<string, int> counts = new(StringComparer.Ordinal);
    public ButtonNameMode Mode { get; private set; } = ButtonNameMode.UntilKnown;
    public IReadOnlyDictionary<string, int> Counts => counts;
    public event Action? Changed;
    // The lines of buttons that went away under the pointer, for the lines that take their places.
    private readonly List<HeldNames> held = new();
    public void Hold(HeldNames line) { held.RemoveAll(old => old.Steps.Keys.Any(line.Steps.ContainsKey)); held.Add(line); }
    // What a line with these keys goes on showing while the pointer is where the line before it was. A pointer elsewhere ends them all.
    public HeldNames? HeldAt((double X, double Y)? pointer, IEnumerable<string> keys)
    {
        held.RemoveAll(line => pointer is not { } at || !line.Has(at.X, at.Y));
        return held.Count == 0 ? null : held.FirstOrDefault(line => keys.Any(line.Steps.ContainsKey));
    }

    public static string Word(ButtonNameMode mode) => mode == ButtonNameMode.Always ? "always" : mode == ButtonNameMode.Never ? "never" : "until";
    public static bool IsMode(string? word) => word is "until" or "always" or "never";
    public static bool IsKey(string? key) => !string.IsNullOrEmpty(key) && key.Length <= MaxKeyLength && key.All(c => c is >= '!' and <= '~' && c != '/');

    public int Count(string key) => counts.TryGetValue(key, out int n) ? n : 0;

    public FaceStep StepOf(string key) => Mode switch
    {
        ButtonNameMode.Always => FaceStep.Named,
        ButtonNameMode.Never => FaceStep.Quiet,
        _ => Count(key) >= KnownAfter ? FaceStep.Quiet : FaceStep.Named,
    };

    public bool SetMode(string word)
    {
        if (!IsMode(word)) throw J.Error("button_names", "expected until, always or never");
        ButtonNameMode next = word == "always" ? ButtonNameMode.Always : word == "never" ? ButtonNameMode.Never : ButtonNameMode.UntilKnown;
        if (Mode == next) return false;
        Mode = next;
        Safe.Raise(Changed);
        return true;
    }

    public bool Use(string key)
    {
        if (!IsKey(key)) return false;
        int current = Count(key);
        if (current >= KnownAfter) return false;
        if (current == 0 && counts.Count >= MaxEntries) return false;
        counts[key] = current + 1;
        Safe.Raise(Changed);
        return true;
    }

    public bool SetCount(string key, int count)
    {
        if (!IsKey(key) || count is < 0 or > KnownAfter) return false;
        if (count == 0) { if (!counts.Remove(key)) return false; Safe.Raise(Changed); return true; }
        if (!counts.ContainsKey(key) && counts.Count >= MaxEntries) return false;
        if (Count(key) == count) return false;
        counts[key] = count;
        Safe.Raise(Changed);
        return true;
    }

    public bool Reset()
    {
        if (counts.Count == 0) return false;
        counts.Clear();
        Safe.Raise(Changed);
        return true;
    }

    // Whether an act was a use of its row's button: a press of it, or of the row's key. A row that a menu, the palette or a script ran
    // teaches nothing about the button, and to agree to its question is no second use.
    public static bool IsUse(UserEvent? asked) => asked is { Kind: "key" } or { Kind: "click", Saw: null, Confirms: false };

    // A key that the session answered itself and that changed the solve: the host's own chord of Undo or Redo, which no row of the window
    // carries out.
    public bool UseKey(string chord) => new[] { SessionRows.Undo, SessionRows.Redo }.FirstOrDefault(row => SessionRows.HostBinds(row, chord)) is { } known && Use(known);

    // Maps an executed command row and its argument to the face key(s) whose button was used.
    public static void Record(ButtonNames names, RowFaces faces, string command, string? argument)
    {
        if (command == "layout.focus.toggle") { names.Use("workspace.set@focus"); names.Use(command); return; }
        if (command == "layout.maximise.toggle") { names.Use("workspace.set@maximise"); names.Use("workspace.set@restore"); names.Use(command); return; }
        if (command == Rooms.Row && Rooms.Older("workspace.set", argument)) command = "workspace.set";
        if (command == "workspace.set" && argument != null && argument.StartsWith("layout:", StringComparison.Ordinal))
        {
            string part = argument.Substring(7);
            if (part == "maximise") { names.Use("workspace.set@maximise"); names.Use("workspace.set@restore"); return; }
            names.Use(faces.KeyOf(command, part));
            return;
        }
        if (command == "operation.preview" && argument != null && argument.StartsWith("history:", StringComparison.Ordinal)) { names.Use("operation.preview@history"); return; }
        if (command == "operation.phase.edit" && argument != null && argument.StartsWith(SolveDraft.Enters, StringComparison.Ordinal)) { names.Use("operation.phase.edit@write"); return; }
        if (command == "operation.phase.edit" && argument != null && argument.StartsWith(SolveDraft.Drops, StringComparison.Ordinal)) { names.Use("operation.phase.edit@drop"); return; }
        names.Use(faces.KeyOf(command, argument));
    }
}

// What a line showed when it was made anew under the pointer, as a panel and the whole frame are: where it was in the window, and the
// steps by key. The line that takes its place has no place of its own yet, so its keys say which one it is.
public sealed record HeldNames(double Left, double Top, double Right, double Bottom, IReadOnlyDictionary<string, FaceStep> Steps)
{
    public bool Has(double x, double y) => x >= Left && x < Right && y >= Top && y < Bottom;
}

// What one line of buttons shows, by the buttons' keys, so that buttons which are made anew are the same ones. The names of a line stand
// together or not at all: without the room for each of them it shows icons alone. While the pointer is on the line, a name that is known
// by now stays, so that no button moves under it.
public sealed class NameGroupState
{
    private readonly Dictionary<string, FaceStep> shown = new(StringComparer.Ordinal);
    public IReadOnlyDictionary<string, FaceStep> Steps => shown;
    // Whether a change stands back until the pointer has left.
    public bool Waits { get; private set; }

    public FaceStep Shown(string key) => shown.TryGetValue(key, out FaceStep step) ? step : FaceStep.Quiet;
    public void Take(IReadOnlyDictionary<string, FaceStep> steps) { foreach (var (key, step) in steps) shown.TryAdd(key, step); }

    // `still`: the pointer is on the line, and the line has the room it had. `fits`: whether the line has room with these steps.
    public void Sync(ButtonNames names, IReadOnlyCollection<string> keys, bool still, Func<Func<string, FaceStep>, bool> fits)
    {
        bool room = fits(names.StepOf); var next = new Dictionary<string, FaceStep>(StringComparer.Ordinal);
        Waits = false;
        foreach (string key in keys)
        {
            FaceStep want = room ? names.StepOf(key) : FaceStep.Quiet;
            if (still && shown.TryGetValue(key, out FaceStep now) && now != want) (Waits, want) = (true, now);
            next[key] = want;
        }
        if (Waits && !fits(key => next[key]))
        {
            Waits = false;
            foreach (string key in keys) next[key] = FaceStep.Quiet;
        }
        // The keys that are away for a moment keep their steps while the pointer is here: their buttons are being made anew.
        if (!still) shown.Clear();
        foreach (var (key, step) in next) shown[key] = step;
    }
}

// Q3.1: visible words for the orbit rail's bars and working-orbit count without needing the pointer.
public static class OrbitRailWords
{
    public const string Row = "orbit.switch";
    public const string BarWords = "Bars: pieces not home";

    public static string Line(string? summary, bool undefined)
    {
        if (undefined) return BarWords + " · " + Numeral.Undefined.Word;
        return string.IsNullOrEmpty(summary) ? BarWords : BarWords + " · " + summary;
    }
}
