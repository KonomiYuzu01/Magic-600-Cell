using System;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

internal static partial class Program
{
    private static void D02StatusPatterns()
    {
        const string path = "data/design/status-patterns.json";
        string text = Read(path);
        foreach (var theme in Themes())
        {
            var tokens = new TokenSet(Design, theme, Design.Densities[0], 1);
            var table = StatusPatterns.Parse(text, tokens);
            Equal(table.Patterns.Select(p => p.Shape).Distinct().Count(), 5);
            Equal(table.Marks.Select(m => m.Shape).Distinct().Count(), 4);
            var fixture = StatusPatterns.ReadFixture(Read("data/samples/jumble/status-fixture.json"), CorePlaces.Pieces);
            Equal(fixture.Cap, 0);
            Equal(fixture.State, "wj-ia-300");
            Check(fixture.Statuses.SelectMany(x => x).Distinct().Count() == fixture.Statuses.Sum(x => x.Length),
                "fixture patterns overlap");

            int[][] patterns = { new[] { 1, 2 }, new[] { 2 }, new[] { 3, 4 }, new[] { 1, 3 }, new[] { 2, 4, 5 } };
            int[][] marks = { new[] { 1, 3 }, new[] { 2 }, new[] { 3 }, new[] { 4 } };
            var bytes = table.Encode(7, patterns, marks);
            Check(bytes.SequenceEqual(new byte[] { 0, 9, 18, 28, 35, 5, 0 }), "status priority or mark bits differ");
            var kinds = new[] { ProtectionKinds.Orbit, ProtectionKinds.Position, ProtectionKinds.Identity, ProtectionKinds.Block };
            Check(kinds.All(kind => StatusPatterns.KindOf(StatusPatterns.MarkCode(kind)) == kind)
                  && table.Marks.Select(mark => StatusPatterns.KindOf(mark.Code)).SequenceEqual(kinds),
                "the scene's marks do not name the rail's four ProtectionKinds");
            Check(table.Encode(7, patterns.Select(_ => Array.Empty<int>()).ToArray(), marks.Select(_ => Array.Empty<int>()).ToArray())
                .All(b => b == 0), "cleared sets left a status byte");

            foreach (var bad in new[] {
                text.Replace("\"hatch\"", "\"cross_hatch\"", StringComparison.Ordinal),
                text.Replace("\"state.invalid\"", "\"not.a.token\"", StringComparison.Ordinal),
                text.Replace("\"spacing\": 6", "\"spacing\": 1", StringComparison.Ordinal),
            })
            {
                bool refused = false;
                try { StatusPatterns.Parse(bad, tokens); } catch (InvalidDataException) { refused = true; }
                Check(refused, "an invalid status table was accepted");
            }
        }
    }

    private static void D02StatusJustMovedAndRoles()
    {
        var tokens = new TokenSet(Design, Themes()[0], Design.Densities[0], 1);
        var table = StatusPatterns.Parse(Read("data/design/status-patterns.json"), tokens);
        // Never #1: conflict, protected, unchecked_prefix, preview and stale all override just_moved (6),
        // marks (bits 3..5) and roles (bits 6..7) coexist without replacing any pattern or mark.
        int[][] patterns = { new[] { 1 }, new[] { 2 }, new[] { 3 }, new[] { 4 }, new[] { 5 } };
        int[][] marks = { new[] { 1, 6 }, new[] { 2 }, Array.Empty<int>(), Array.Empty<int>() };
        int[] justMoved = { 1, 2, 3, 4, 5, 6 };
        var stripRoles = new StripRoles(33, new StripTarget(new StripPlace(7, 2), 6, 1, true), null, null);
        var roles = StatusPatterns.RolesOf(stripRoles, 8);
        Check(roles[0].SequenceEqual(new[] { 2 }) && roles[1].SequenceEqual(new[] { 6 }) && roles[2].Length == 0,
            "target/wanted from solve.roles and empty in_the_way");
        var bytes = table.Encode(8, patterns, marks, justMoved, roles);
        Equal(bytes[1], (byte)(StatusPatterns.Protected | (1 << 3)));
        Equal(bytes[2], (byte)(StatusPatterns.Conflict | (2 << 3) | (StatusPatterns.RoleTarget << 6)));
        Equal(bytes[3], StatusPatterns.UncheckedPrefix);
        Equal(bytes[4], StatusPatterns.Preview);
        Equal(bytes[5], StatusPatterns.Stale);
        Equal(bytes[6], (byte)(StatusPatterns.JustMoved | (1 << 3) | (StatusPatterns.RoleWanted << 6)));
        // Without roles or justMoved, output is byte-for-byte identical to the 3-arg Encode.
        Check(table.Encode(8, patterns, marks, null, null).SequenceEqual(table.Encode(8, patterns, marks)),
            "default Encode differs");
        // Never #5: role table validation refuses unknown shape, out-of-range width, and unknown colour token.
        const string validRoles = """
            {"format":"magic600-role-styles/1","roles":{
              "target":{"shape":"solid","colour":"state.preview","width":0.08},
              "wanted":{"shape":"double","colour":"state.protected","width":0.10},
              "in_the_way":{"shape":"broken","colour":"state.invalid","width":0.06}
            }}
            """;
        var parsed = StatusPatterns.ParseRoles(validRoles, tokens);
        Equal(parsed.Entries.Count, 3);
        // Repair #3: RoleTable has a private constructor only, so no caller can construct an out-of-range code (e.g. 4).
        Equal(typeof(StatusPatterns.RoleTable).GetConstructors().Length, 0, "RoleTable must have no public constructor");
        Check(parsed.Entries.Select(e => e.Code).SequenceEqual(new byte[] { 1, 2, 3 }), "role codes must be 1..3");
        foreach (var bad in new[] {
            validRoles.Replace("\"solid\"", "\"zigzag\"", StringComparison.Ordinal),
            validRoles.Replace("0.08", "0.5", StringComparison.Ordinal),
            validRoles.Replace("0.08", "0.001", StringComparison.Ordinal),
            validRoles.Replace("\"state.invalid\"", "\"not.a.token\"", StringComparison.Ordinal),
            validRoles.Replace("\"in_the_way\":{\"shape\":\"broken\",\"colour\":\"state.invalid\",\"width\":0.06}",
                "\"in_the_way\":{\"shape\":\"broken\",\"colour\":\"state.invalid\",\"width\":0.06},\"extra\":{\"shape\":\"solid\",\"colour\":\"state.preview\",\"width\":0.05}", StringComparison.Ordinal),
        })
        {
            bool refused = false;
            try { StatusPatterns.ParseRoles(bad, tokens); } catch (InvalidDataException) { refused = true; }
            Check(refused, "an invalid role table was accepted");
        }
        // Repair #4, and P2.26: the shipped table has the sixth entry, just_moved, in code 6. One of 5 entries leaves row 6 empty; one of 7 is refused.
        string shipped = Read("data/design/status-patterns.json");
        Equal(table.Patterns.Count, 6);
        Equal(table.Patterns[5].Code, StatusPatterns.JustMoved);
        string fivePatterns = System.Text.RegularExpressions.Regex.Replace(shipped, ",\\s*\"just_moved\": \\{[^}]*\\}", "");
        Check(fivePatterns != shipped, "the sixth entry was not found");
        var table5 = StatusPatterns.Parse(fivePatterns, tokens);
        Equal(table5.Patterns.Count, 5);
        Check(table5.Patterns.All(e => e.Code != StatusPatterns.JustMoved), "5-entry table must leave row 6 empty");
        string sixPatterns = fivePatterns.Replace("\"stale\": {",
            "\"just_moved\": {\"shape\": \"stripes\", \"colour\": \"state.preview\", \"spacing\": 8, \"width\": 0.25, \"angle\": 0.5}, \"stale\": {", StringComparison.Ordinal);
        var table6 = StatusPatterns.Parse(sixPatterns, tokens);
        Equal(table6.Patterns.Count, 6);
        Equal(table6.Patterns[5].Code, StatusPatterns.JustMoved);
        Equal(table6.Patterns[5].ShapeCode, 5u);
        string sevenPatterns = sixPatterns.Replace("\"stale\": {",
            "\"extra\": {\"shape\": \"hatch\", \"colour\": \"state.preview\", \"spacing\": 8, \"width\": 0.25, \"angle\": 0.5}, \"stale\": {", StringComparison.Ordinal);
        bool refusedSeven = false;
        try { StatusPatterns.Parse(sevenPatterns, tokens); } catch (InvalidDataException) { refusedSeven = true; }
        Check(refusedSeven, "7 pattern entries must be refused");
    }

    private static void D02DraftRowsWithStatusRequests()
    {
        const string request = "ADR-D01.65";
        using var rows = JsonDocument.Parse(Read("data/design/command-rows-d02.json"));
        var commands = rows.RootElement.GetProperty("commands").EnumerateArray().ToArray();
        var end = commands.TakeLast(2).ToArray();
        Equal(end[0].GetProperty("id").GetString(), "protection.pick.set");
        Equal(end[1].GetProperty("id").GetString(), "status.sample.show");
        Check(end.All(row => row.GetProperty("request").GetString() == request), "the status row request differs");
        Equal(commands.Count(row => row.TryGetProperty("request", out var value) && value.GetString() == request), 2);
        // This request spans two prefixes. Its exact two IDs are pinned above before the shared registry check.
        D01ItemRequests.Add(request, "");
        d02StatusCommandLabels = true;
        try { D02DraftRowsAbsentFromTable(); }
        finally
        {
            d02StatusCommandLabels = false;
            D01ItemRequests.Remove(request);
        }
    }
}
