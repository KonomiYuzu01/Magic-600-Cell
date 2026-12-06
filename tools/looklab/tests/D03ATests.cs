using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

// ADR-D03, track A (registry and reach): its console tests. Program.cs registers this list once (build step A0); the
// track adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03ATests() => new (string, Action)[]
    {
        ("D03DraftRowsAbsentFromTable", D03DraftRowsAbsentFromTable),
    };

    // A0 (build framework, part 1, section 5): every ADR-D03 draft row is absent from the command table, carries no key,
    // names its request and repeats no id of the other draft files (the registry refuses a repeated id). A row is deleted
    // from command-rows-d03.json the day this test fails because the table gained its id.
    private static void D03DraftRowsAbsentFromTable()
    {
        using var table = JsonDocument.Parse(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        var tableIds = table.RootElement.GetProperty("commands").EnumerateArray().Select(row => row.GetProperty("id").GetString()).ToHashSet();
        var otherIds = new HashSet<string?>();
        foreach (string other in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json" })
        {
            using var file = JsonDocument.Parse(Read(other));
            otherIds.UnionWith(file.RootElement.GetProperty("commands").EnumerateArray().Select(row => row.GetProperty("id").GetString()));
        }
        using var rows = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        Equal(rows.RootElement.GetProperty("format").GetString(), "magic600-design-command-rows");
        var commands = rows.RootElement.GetProperty("commands").EnumerateArray().ToArray();
        var ids = commands.Select(row => row.GetProperty("id").GetString()).ToArray();
        Sequence(ids, new[] { "appearance.high_contrast.set", "camera.link", "learn.card.open", "learn.level.try" }, "the D03 draft rows differ");
        Equal(ids.Distinct().Count(), ids.Length, "a D03 draft row is repeated");
        foreach (var row in commands)
        {
            string id = row.GetProperty("id").GetString()!;
            Check(!tableIds.Contains(id), id + " is in the command table: delete its draft row");
            Check(!otherIds.Contains(id), id + " repeats a row of another draft file");
            Check(!row.TryGetProperty("key", out _) && !row.TryGetProperty("keys", out _), id + " carries a key");
            Check(row.TryGetProperty("request", out var request) && request.GetString() is { Length: > 0 }, id + " names no request");
            Check(row.GetProperty("label").GetString() is { Length: > 0 }, id + " has no label");
        }
        // No default key: the default keymap binds none of them.
        string keymap = Read("data/design/keymap.json");
        foreach (string? id in ids) Check(!keymap.Contains("\"" + id + "\"", StringComparison.Ordinal), id + " has a default key");
    }
}
