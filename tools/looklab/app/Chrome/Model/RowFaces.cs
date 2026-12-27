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
}
