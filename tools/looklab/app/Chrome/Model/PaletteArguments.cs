using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The acceptance run of 8 December 2026 (A1): the argument a palette row takes. Words: what the help line names and
// argument entry asks for. Example: one argument of that form, as typed after the row's id. Kinds: the command table's
// kinds of its words, in order, which read the last words of a filter as the argument (ArgumentReader). Needed: the
// row never runs without it; a row that also runs bare (orbit.switch steps to the next orbit) is not Needed.
// K2 P0 (R6 of ADR-D03's acceptance): Words and Example are schematic ("p####", "O##"). They never name a position, a
// piece, an orbit or a cap, which a solver could take as an answer, and no handler takes them as they stand.
public sealed record ArgumentForm(string Words, string Example, IReadOnlyList<string> Kinds, bool Needed = true)
{
    // K2 P0 (R5): an argument of several words has the words of each, in the order of Kinds; one word has only Words.
    public IReadOnlyList<string>? Parts { get; init; }

    // K2 gap 26w: the words of a row that needs one of them and nothing else, or none.
    public string[] Choices => Needed && Kinds.Count == 1 && Kinds[0].Contains('|') ? Kinds[0].Split('|') : Array.Empty<string>();

    // The words of this form that an argument gives already, each spelled as the handler reads it, or null where it is
    // no beginning of one: a word of the wrong kind is the handler's to refuse, and a whole argument lacks nothing.
    public IReadOnlyList<string>? Begun(string? argument)
    {
        if (argument == null) return Array.Empty<string>();
        string[] words = argument.Split(CallLine.Join);
        if (words.Length >= Kinds.Count) return null;
        string?[] read = words.Select((word, i) => ArgumentReader.Read(Kinds[i], word)).ToArray();
        return read.Any(word => word == null) ? null : read.OfType<string>().ToArray();
    }

    // What is still asked for after an argument's first words, and one call's argument with those words in it.
    public string Missing(string? given) =>
        Parts != null && Begun(given) is { Count: > 0 } have ? string.Join(" and ", Parts.Skip(have.Count)) : Words;
    public string ExampleFrom(string? given) =>
        Begun(given) is { Count: > 0 } have ? string.Join(CallLine.Join, have.Concat(Example.Split(CallLine.Join).Skip(have.Count))) : Example;
}

// The acceptance run of 8 December 2026 (A1 b): one word read as an argument of a kind: a position (p0412), a piece
// (pc0012), an object (either of them), an orbit (O12), a cap's cell (C92), or one value of a choice (A|B). The word comes
// back spelled as the row's handler reads it, or null where it is no such argument. It reads; it never runs a row.
public static class ArgumentReader
{
    // The cap naming row is a draft row with no typed arguments: its number is this kind.
    public const string CapNumber = "CapNumber";
    // K2 gap package 12: the name of a piece or a place, whole or short. The host reads it.
    public const string ObjectName = "ObjectName";

    public static string? Read(string kind, string word)
    {
        string clean = word.Trim();
        if (clean.Length == 0) return null;
        switch (kind.TrimEnd('?'))
        {
            case "PositionId": return Numbered(clean, "p");
            case "PieceId": return Numbered(clean, "pc");
            case "CanonicalObjectRef": return Numbered(clean, "pc") ?? Numbered(clean, "p");
            case "OrbitId": return Numbered(clean, "O");
            case ObjectName: return Regex.IsMatch(clean, @"^@?(O[0-9]+\.)?C[0-9]+\.[0-9a-z]+$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant) ? clean : null;
            case CapNumber: return CapNaming.Parse(clean).Cap is int cap ? CapNaming.Cell(cap) : null;
        }
        // A choice between listed values; a union of references is no choice (CallLine reads it the same way).
        string[] values = kind.Split('|').Select(value => value.Trim()).ToArray();
        if (values.Length < 2 || values.All(value => value.EndsWith("Ref", StringComparison.Ordinal))) return null;
        return values.FirstOrDefault(value => string.Equals(value, clean, StringComparison.OrdinalIgnoreCase));
    }

    // A prefix and digits, the prefix in either case; it comes back as the handlers spell it ("P0412" is p0412).
    private static string? Numbered(string word, string prefix) =>
        word.Length > prefix.Length && word.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) && Digits(word.Substring(prefix.Length))
            ? prefix + word.Substring(prefix.Length) : null;

    private static bool Digits(string text) => text.Length > 0 && text.All(c => c is >= '0' and <= '9');
}

// The acceptance run of 8 December 2026 (A1, A2, A4): the argument forms of the rows the sample carries out. Set Target
// takes one position (the sample reads its Wanted piece from the position), Assign Buffer a role and a position, Locate
// a piece or a position of the working orbit, the orbit switch an orbit, and the cap naming row of the shell's sample
// mode a cap's cell. The switch and the cap row also run bare: the switch steps and the cap row opens its prompt.
public static class SampleArguments
{
    private static readonly IReadOnlyDictionary<string, ArgumentForm> Forms = new Dictionary<string, ArgumentForm>(StringComparer.Ordinal)
    {
        ["target.current.set"] = new("a position p####", "p####", new[] { "PositionId" }),
        ["buffer.assign"] = new("the role A or B and a position p####", "role:p####", new[] { "A|B", "PositionId" }) { Parts = new[] { "the role A or B", "a position p####" } },
        [ObjectRows.LocateRow] = new("a piece pc#### or a position p#### of the working orbit", "pc####", new[] { "CanonicalObjectRef" }),
        ["orbit.switch"] = new("an orbit O##", "O##", new[] { "OrbitId" }, false),
        [CapRow] = Cap,
    };
    internal const string CapRow = "jumble.cap.name";
    internal static ArgumentForm Cap => new("a cap " + CapNaming.Form, CapNaming.Form, new[] { ArgumentReader.CapNumber }, false);

    public static ArgumentForm? Form(string command) => Forms.TryGetValue(command, out ArgumentForm? form) ? form : null;
}

// K2 gap package 12: the rows of the live window whose argument the palette asks for, or has a row for each word of.
public static class LiveArguments
{
    public static ArgumentForm? Form(string command) => command switch
    {
        Found.Row => new(Found.Form, "O##.C##.abc", new[] { ArgumentReader.ObjectName }),
        // K2 task M3: the bare row takes the selected piece, so it asks for no name.
        SolveStrip.TargetRow => new(Found.Form, "O##.C##.abc", new[] { ArgumentReader.ObjectName }, false),
        SolveStrip.BufferRow => new("the role A or B and a place @O##.C##.abc", "role:@O##.C##.abc", new[] { "A|B", ArgumentReader.ObjectName }) { Parts = new[] { "the role A or B", "a place @O##.C##.abc" } },
        OwnView.PoseTreeRow => new("a piece O##.C##.abc and optionally left or right", "O##.C##.abc", new[] { ArgumentReader.ObjectName }, false),
        SampleArguments.CapRow => SampleArguments.Cap,
        "file.document.new" => new("log or script", "script", new[] { "log|script" }),
        _ => null,
    };
}

// The acceptance run of 8 December 2026 (A4): a buffer's step passes the Target and the other buffer, as the Target's own
// step passes both buffers (T3-M2-2), so a step never makes an ill-formed tuple; where every unfinished position is one
// of them it refuses and says so. A position the solver names outright, and any other argument, goes to AssignBuffer as
// it was, and is taken as named. K2 P0 (R3 of ADR-D03's acceptance): the step is asked for by its name, "A:next" or
// "B:next"; a role alone names no position, and AssignBuffer refuses it.
public static class BufferSteps
{
    public static string? AssignBufferPassing(this SolvingDemo demo, string? argument)
    {
        string[] parts = (argument ?? "").Split(CallLine.Join); string role = parts[0].Trim().ToUpperInvariant();
        if (role is not ("A" or "B") || parts.Length != 2 || !string.Equals(parts[1].Trim(), SolvingDemo.NextWord, StringComparison.OrdinalIgnoreCase)) return demo.AssignBuffer(argument);
        SolvingState state = demo.State;
        int? now = role == "A" ? state.BufferA : state.BufferB, other = role == "A" ? state.BufferB : state.BufferA;
        IReadOnlyList<int> unfinished = state.Unfinished();
        int[] open = unfinished.Where(p => p != state.Target && p != other).ToArray();
        if (open.Length == 0)
            return unfinished.Count == 0 ? "no unfinished position is listed in this orbit"
                : "every unfinished position in this orbit is the Target or Buffer " + (role == "A" ? "B" : "A");
        // The next unfinished position after the buffer's own, in position-id order, round and round (SolvingDemo.Step).
        int to = open.FirstOrDefault(p => now == null || p > now, open[0]);
        return demo.AssignBuffer(role + CallLine.Join + OrbitAtlas.Position(to));
    }
}
