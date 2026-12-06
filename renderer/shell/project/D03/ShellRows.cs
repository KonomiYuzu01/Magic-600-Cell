using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>
/// One track's rows in the ADR-D03 shell (build step A0, the seams). A track adds its handlers, its refusals and its
/// dump fields in its own RowsX.cs, never in ShellChrome or ShellJumble.
/// </summary>
public interface IShellRows
{
    /// <summary>Whether this track carries out the row with this argument.</summary>
    bool Handles(string command, string? argument);
    /// <summary>Why the row cannot run now, or null when it can.</summary>
    string? Unavailable(string command, string? argument);
    /// <summary>Carries out the row; <paramref name="asked"/> is the user event that asked for it, if any.</summary>
    void Execute(string command, string? argument, UserEvent? asked);
    /// <summary>Adds this track's fields to one dump line's d03 object.</summary>
    void Dump(IDictionary<string, object?> line);
}

/// <summary>
/// The ordered list of the tracks' rows, A to E. ShellChrome consults it once in Unavailable, before its last arm, and
/// once at the end of ExecuteAt's switch, so every existing arm keeps its order and wins over the list. The list is
/// consulted only with D02 on (--d02): without it nothing here runs and no D03 row is registered.
/// </summary>
public static class ShellRows
{
    /// <summary>ADR-D03's draft rows (tools/looklab/data/design/command-rows-d03.json, staged as design/).</summary>
    public const string DraftFile = "command-rows-d03.json";

    /// <summary>The tracks' rows, registered in track order.</summary>
    public static readonly IReadOnlyList<IShellRows> List = new IShellRows[]
    {
        new RowsA(), new RowsB(), new RowsC(), new RowsD(), new RowsE(),
    };

    private static readonly HashSet<string> DraftIds = new(StringComparer.Ordinal);

    /// <summary>The ids of ADR-D03's draft rows that this run registered.</summary>
    public static IReadOnlyCollection<string> Drafts => DraftIds;

    private static bool On => ShellJumble.On;

    /// <summary>Registers the draft rows after the table's and D02's, with D02 on; returns their ids.</summary>
    public static IReadOnlyList<string> AddDrafts(CommandRegistry registry, string folder)
    {
        DraftIds.Clear();
        if (!On)
        {
            return Array.Empty<string>();
        }
        var rows = File.ReadAllText(Path.Combine(folder, DraftFile));
        var drafts = new CommandRegistry();
        drafts.AddRows(rows);
        registry.AddRows(rows);
        DraftIds.UnionWith(drafts.Order);
        return drafts.Order.ToArray();
    }

    /// <summary>Whether a track's rows carry out this row now (D02 on only).</summary>
    public static bool Handles(string command, string? argument) => On && Owner(command, argument) != null;

    /// <summary>Whether the list has an answer for this row: a track's, or a D03 draft row's reason.</summary>
    public static bool Answers(string command, string? argument) =>
        On && (Owner(command, argument) != null || DraftIds.Contains(command));

    /// <summary>The track's reason, or the draft reason for a D03 draft row no track carries out yet.</summary>
    public static string? Unavailable(string command, string? argument) =>
        Owner(command, argument) is { } rows ? rows.Unavailable(command, argument) : ShellJumble.DraftReason;

    /// <summary>Carries out the row by the first track that handles it.</summary>
    public static void Execute(string command, string? argument, UserEvent? asked) =>
        Owner(command, argument)?.Execute(command, argument, asked);

    /// <summary>Writes the d03 object of one dump line: each track's fields, in track order.</summary>
    public static void Dump(Utf8JsonWriter json)
    {
        var line = new SortedDictionary<string, object?>(StringComparer.Ordinal);
        foreach (var rows in List)
        {
            rows.Dump(line);
        }
        json.WritePropertyName("d03");
        JsonSerializer.Serialize(json, line);
    }

    private static IShellRows? Owner(string command, string? argument) =>
        List.FirstOrDefault(rows => rows.Handles(command, argument));
}
