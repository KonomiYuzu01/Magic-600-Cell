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
        ("D03A1RowsReadBeforeThePress", D03A1RowsReadBeforeThePress),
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

    // A1 (D03-P-29, D03-P-27, D03-P-24; ADR-D01.17): a control reads its row's state before the press, in the palette's
    // and the context menu's words; the commit bar commits through the table's operation.execute, and the default keymap
    // is unchanged (PV-7).
    private static void D03A1RowsReadBeforeThePress()
    {
        Check(Magic600.Chrome.RowGate.Why(null, "macro.save", null) == null && Magic600.Chrome.RowGate.Tip(null, "macro.save", null) == null, "a control without a host is off");
        Func<string, string?, string?> host = (command, argument) => command == "macro.save" ? "not in this build yet" : argument == null && command == "history.entry.toggle" ? "it needs the id of an entry" : null;
        Equal(Magic600.Chrome.RowGate.Tip(host, "macro.save", null), "Unavailable: not in this build yet");
        Equal(Magic600.Chrome.RowGate.Tip(host, "history.entry.toggle", null), "Unavailable: it needs the id of an entry");
        Check(Magic600.Chrome.RowGate.Tip(host, "history.entry.toggle", "E3") == null && Magic600.Chrome.RowGate.Why(host, "session.redo", null) == null, "an available row reads unavailable");
        Check(Read("app/Chrome/Ui/CommandPalette.cs").Contains("$\"Unavailable: {row.Unavailable}", StringComparison.Ordinal), "the palette's word for an unavailable row changed");
        string panels = Read("app/Chrome/Ui/SessionPanels.cs");
        string bar = panels.Substring(panels.IndexOf("public sealed partial class CommitBar", StringComparison.Ordinal));
        bar = bar.Substring(0, bar.IndexOf("public sealed partial class PreviewPanel", StringComparison.Ordinal));
        Check(bar.Contains("Safe.Raise(Command, \"operation.execute\", null)", StringComparison.Ordinal) && !bar.Contains("\"operation.preview.commit\"", StringComparison.Ordinal), "the bar does not commit through operation.execute");
        string keymap = Read("data/design/keymap.json");
        Check(!keymap.Contains("\"operation.execute\"", StringComparison.Ordinal) && keymap.Contains("\"operation.preview.commit\"", StringComparison.Ordinal), "the default keymap changed (PV-7)");
        Check(Read("app/Live/LabDemo.cs").Contains("case \"operation.execute\":", StringComparison.Ordinal), "the sample host does not commit through operation.execute");
    }
}
