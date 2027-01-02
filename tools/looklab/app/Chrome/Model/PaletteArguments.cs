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
        "file.document.new" => new("log, script, notebook or note", "notebook", new[] { "log|script|notebook|note" }),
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

public enum ArgumentFieldKind { Number, Choice, Piece, Cap, Orbit, File, Text }

public sealed record FormFieldSpec(string Name, string Kind, ArgumentFieldKind FieldKind, bool Optional,
    IReadOnlyList<string> Choices, string Placeholder)
{
    /// <summary>A choice as it is shown.</summary>
    public string Shown(string choice) => Kind.TrimEnd('?').Trim() == "PhaseId" ? SolveMacroWords.Part(choice) : choice;
}

// Q3.3: in-place argument form for a palette row that lacks inputs. Holds typed values and per-field errors across refusals.
public sealed class PaletteForm
{
    public const int CompletionsShown = 6;
    public const string NoColon = "Leave out the colon: it separates what the command takes";
    private static bool IsInternal(string kind) => kind.TrimEnd('?') is
        "ActionHint" or "Revision" or "RevisionRef" or "StateRef" or "SessionRef" or "ProvenanceBlock" or CallLine.Token;
    private readonly string[] values;
    private readonly string?[] errors;
    public PaletteRow Row { get; }
    public string QueryKept { get; }
    public IReadOnlyList<FormFieldSpec> Fields { get; }
    public IReadOnlyList<string> Values => values;
    public IReadOnlyList<string?> Errors => errors;
    public string? GeneralError { get; private set; }
    public int ActiveField { get; set; }

    private PaletteForm(PaletteRow row, string queryKept, IReadOnlyList<FormFieldSpec> fields)
    {
        Row = row; QueryKept = queryKept; Fields = fields;
        values = new string[fields.Count];
        Array.Fill(values, "");
        errors = new string?[fields.Count];
    }

    public static FormFieldSpec Classify(string name, string kind)
    {
        bool optional = kind.EndsWith('?');
        string clean = kind.TrimEnd('?').Trim();
        if (clean.Contains('|'))
        {
            string[] parts = clean.Split('|').Select(p => p.Trim()).Where(p => p.Length > 0).ToArray();
            if (parts.Length >= 2 && !parts.All(p => p.EndsWith("Ref", StringComparison.Ordinal)))
                return new FormFieldSpec(name, kind, ArgumentFieldKind.Choice, optional, parts, string.Join(" / ", parts));
        }
        return clean switch
        {
            "Bool" => new(name, kind, ArgumentFieldKind.Choice, optional, new[] { "on", "off" }, "on / off"),
            "PhaseId" => new(name, kind, ArgumentFieldKind.Choice, optional, new[] { "Prepare", "Core", "Cleanup" }, "the way there / the act / the way back"),
            "LogFormat" => new(name, kind, ArgumentFieldKind.Choice, optional, new[] { "1.0", "0.4", "mpult" }, "1.0 / 0.4 / mpult"),
            "DensityPresetId" => new(name, kind, ArgumentFieldKind.Choice, optional, new[] { "compact", "default", "comfortable" }, "compact / default / comfortable"),
            "ThemeFamilyId" => new(name, kind, ArgumentFieldKind.Choice, optional, new[] { "graphite", "paper" }, "graphite / paper"),
            "Nat" or "PositiveNat" or "ActionNumber" or "Seed" or "WordPosition" or "Int" or "DisplayScale" or "DisplayRotation"
                => new(name, kind, ArgumentFieldKind.Number, optional, Array.Empty<string>(), clean is "DisplayScale" or "DisplayRotation" ? "number" : "whole number"),
            _ when clean.StartsWith("PositiveNat<", StringComparison.Ordinal)
                => new(name, kind, ArgumentFieldKind.Number, optional, Array.Empty<string>(), "whole number"),
            "CapId" or "CellId" or ArgumentReader.CapNumber
                => new(name, kind, ArgumentFieldKind.Cap, optional, Array.Empty<string>(), CapNaming.Form),
            "OrbitId" or "OrbitIds"
                => new(name, kind, ArgumentFieldKind.Orbit, optional, Array.Empty<string>(), "O##"),
            "PositionId" => new(name, kind, ArgumentFieldKind.Piece, optional, Array.Empty<string>(), "p####"),
            "PieceId" => new(name, kind, ArgumentFieldKind.Piece, optional, Array.Empty<string>(), "pc####"),
            "CanonicalObjectRef" => new(name, kind, ArgumentFieldKind.Piece, optional, Array.Empty<string>(), "piece or position"),
            ArgumentReader.ObjectName => new(name, kind, ArgumentFieldKind.Piece, optional, Array.Empty<string>(), "O##.C##.abc"),
            "FileRef" or "CheckedFileRef" or "FileDigestRef"
                => new(name, kind, ArgumentFieldKind.File, optional, Array.Empty<string>(), "path to file"),
            _ => new(name, kind, ArgumentFieldKind.Text, optional, Array.Empty<string>(), name),
        };
    }

    public static IReadOnlyList<FormFieldSpec> FieldsOf(ChromeCommand command, ArgumentForm? form = null)
    {
        if (form != null && form.Kinds.Count > 0)
        {
            CommandArgument[] visible = command.Arguments.Where(a => !IsInternal(a.Kind)).ToArray();
            var list = new List<FormFieldSpec>(form.Kinds.Count);
            for (int i = 0; i < form.Kinds.Count; i++)
            {
                string? part = form.Parts != null && i < form.Parts.Count ? form.Parts[i] : null;
                FormFieldSpec field = Classify(i < visible.Length ? visible[i].Name : part ?? "value", form.Kinds[i]);
                // A row that takes a place alone says so with the @ of its form.
                list.Add(form.Kinds[i] == ArgumentReader.ObjectName && part?.Contains('@') == true ? field with { Placeholder = "@" + field.Placeholder } : field);
            }
            return list;
        }
        return command.Arguments.Where(a => !IsInternal(a.Kind))
            .Select(a => Classify(a.Name, a.Kind)).ToArray();
    }

    // A file that a row writes, which need not be there yet; every other file is read and has to be.
    public static bool Writes(FormFieldSpec field) => field.Name == "destination";

    // The field that may hold the sign that parts a call's words, as a path of a drive does: the last one, or a file with nothing
    // but choices after it, which are read from the end.
    private static int Unparted(IReadOnlyList<FormFieldSpec> fields)
    {
        int at = fields.Count - 1;
        while (at > 0 && fields[at].FieldKind == ArgumentFieldKind.Choice) at--;
        return fields[at].FieldKind == ArgumentFieldKind.File ? at : fields.Count - 1;
    }

    // `kept` is what was typed into this row's form before (PaletteModel.Keep); the words that the query gives come before it.
    public static PaletteForm? Open(PaletteRow row, ChromeCommand command, ArgumentForm? form, string queryKept, string? given = null, IReadOnlyList<string>? kept = null)
    {
        IReadOnlyList<FormFieldSpec> fields = FieldsOf(command, form);
        if (fields.Count == 0) return null;
        var built = new PaletteForm(row, queryKept, fields);
        for (int i = 0; i < Math.Min(kept?.Count ?? 0, fields.Count); i++) built.values[i] = kept![i];
        if (!string.IsNullOrEmpty(given))
        {
            List<string> parts = given.Split(CallLine.Join).ToList();
            int over = parts.Count - fields.Count, at = Unparted(fields);
            if (over > 0) { parts[at] = string.Join(CallLine.Join, parts.GetRange(at, over + 1)); parts.RemoveRange(at + 1, over); }
            for (int i = 0; i < parts.Count; i++) if (parts[i].Trim() is { Length: > 0 } part) built.values[i] = part;
        }
        built.ActiveField = Math.Max(0, Array.FindIndex(built.values, v => v.Trim().Length == 0));
        return built;
    }

    public void SetValue(int index, string value)
    {
        if (index < 0 || index >= values.Length) return;
        values[index] = value;
        errors[index] = null;
        GeneralError = null;
    }

    public IReadOnlyList<string> Completions(int index, Func<FormFieldSpec, string, IReadOnlyList<string>>? provider = null)
    {
        if (index < 0 || index >= Fields.Count) return Array.Empty<string>();
        FormFieldSpec field = Fields[index];
        string prefix = values[index].Trim();
        switch (field.FieldKind)
        {
            case ArgumentFieldKind.Choice: return field.Choices;
            case ArgumentFieldKind.Cap:
                if (CapPrompt.Digits(prefix) is not { } digits) return Array.Empty<string>();
                return Enumerable.Range(0, CapLayout.Caps)
                    .Where(c => (c + 1).ToString(System.Globalization.CultureInfo.InvariantCulture).StartsWith(digits, StringComparison.Ordinal))
                    .Take(CompletionsShown).Select(CapNaming.Cell).ToArray();
            case ArgumentFieldKind.Orbit:
                string o = prefix.StartsWith("O", StringComparison.OrdinalIgnoreCase) ? prefix : prefix.All(char.IsDigit) && prefix.Length > 0 ? "O" + prefix : prefix;
                return Enumerable.Range(0, OrbitAtlas.Count).Select(OrbitAtlas.Name)
                    .Where(n => o.Length == 0 || n.StartsWith(o, StringComparison.OrdinalIgnoreCase)).Take(CompletionsShown).ToArray();
            case ArgumentFieldKind.Piece:
            case ArgumentFieldKind.File:
                return provider?.Invoke(field, prefix).Take(CompletionsShown).ToArray() ?? Array.Empty<string>();
            default:
                return Array.Empty<string>();
        }
    }

    public (string? Argument, bool Ok) Validate(Func<string, bool, (string? Path, string? Why)>? resolveFile = null)
    {
        Array.Fill(errors, null); GeneralError = null;
        var parts = new List<string>();
        // The words of a call are told apart by their places alone: a field that is left empty before one that is filled would give its
        // place to the next.
        int last = Array.FindLastIndex(values, v => v.Trim().Length > 0), whole = Unparted(Fields);
        for (int i = 0; i < Fields.Count; i++)
        {
            FormFieldSpec field = Fields[i];
            string raw = values[i].Trim();
            if (raw.Length == 0)
            {
                if (!field.Optional || i < last) errors[i] = $"Enter {field.Name}";
                continue;
            }
            if (i != whole && raw.Contains(CallLine.Join) && !RecordingCall.Is(Row.Command)) { errors[i] = NoColon; continue; }
            string cleanKind = field.Kind.TrimEnd('?').Trim();
            switch (field.FieldKind)
            {
                case ArgumentFieldKind.Number:
                    if (cleanKind is "DisplayScale" or "DisplayRotation")
                    {
                        if (!double.TryParse(raw, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out double d) || !double.IsFinite(d))
                            errors[i] = "Enter a number";
                        else parts.Add(raw);
                    }
                    else
                    {
                        bool okNum = long.TryParse(raw, System.Globalization.NumberStyles.Integer, System.Globalization.CultureInfo.InvariantCulture, out long n);
                        bool positive = cleanKind == "PositiveNat" || cleanKind.StartsWith("PositiveNat<", StringComparison.Ordinal);
                        bool nonNeg = cleanKind is "Nat" or "ActionNumber" or "Seed" or "WordPosition";
                        if (!okNum || (positive && n <= 0) || (nonNeg && n < 0))
                            errors[i] = positive ? "Enter a whole number above zero" : "Enter a whole number";
                        else parts.Add(n.ToString(System.Globalization.CultureInfo.InvariantCulture));
                    }
                    break;
                case ArgumentFieldKind.Choice:
                    string? chosen = field.Choices.FirstOrDefault(c => string.Equals(c, raw, StringComparison.OrdinalIgnoreCase));
                    if (chosen == null) errors[i] = "Choose one of: " + string.Join(", ", field.Choices.Select(field.Shown));
                    else parts.Add(chosen);
                    break;
                case ArgumentFieldKind.Cap:
                    if (ArgumentReader.Read(ArgumentReader.CapNumber, raw) is { } cap) parts.Add(cap);
                    else errors[i] = CapNaming.BadCap;
                    break;
                case ArgumentFieldKind.Orbit:
                    if (ArgumentReader.Read("OrbitId", raw) is { } orb && int.TryParse(orb.AsSpan(1), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out int oi) && oi < OrbitAtlas.Count)
                        parts.Add(orb);
                    else errors[i] = "Enter an orbit from O00 to O34";
                    break;
                case ArgumentFieldKind.Piece:
                    if (cleanKind == "PositionId" && string.Equals(raw, SolvingDemo.NextWord, StringComparison.OrdinalIgnoreCase)) parts.Add(SolvingDemo.NextWord);
                    else if (ArgumentReader.Read(field.Kind, raw) is { } obj) parts.Add(obj);
                    else if (cleanKind == ArgumentReader.ObjectName && SolveFind.Read(raw) is { Name.Length: > 0 } rf && ArgumentReader.Read(ArgumentReader.ObjectName, rf.Name) != null) parts.Add(raw);
                    else errors[i] = "Enter " + field.Placeholder;
                    break;
                case ArgumentFieldKind.File:
                    var (path, why) = resolveFile != null ? resolveFile(raw, !Writes(field)) : FileChoice.ResolveTyped(null, null, raw, false, !Writes(field));
                    if (path == null) errors[i] = why ?? "Enter a valid path";
                    else parts.Add(path);
                    break;
                default:
                    parts.Add(raw);
                    break;
            }
        }
        int bad = Array.FindIndex(errors, e => e != null);
        if (bad >= 0) { ActiveField = bad; return (null, false); }
        if (RecordingCall.Is(Row.Command))
        {
            RecordingCall? rec = RecordingCall.Of(Row.Command, parts);
            if (rec == null) { GeneralError = "Enter the recording name"; return (null, false); }
            return (rec.Argument, true);
        }
        return (parts.Count == 0 ? null : string.Join(CallLine.Join, parts), true);
    }

    public void ApplyRefusal(string label, string refusal)
    {
        Array.Fill(errors, null); GeneralError = null;
        string prefix = label + ": ";
        string clean = refusal.StartsWith(prefix, StringComparison.Ordinal) ? refusal[prefix.Length..] : refusal;
        if (Fields.Count == 1) { errors[0] = clean; ActiveField = 0; return; }
        int target = -1;
        for (int i = 0; i < Fields.Count && target < 0; i++)
        {
            FormFieldSpec f = Fields[i];
            if (clean.Contains(f.Name, StringComparison.OrdinalIgnoreCase)) target = i;
            else if (f.FieldKind == ArgumentFieldKind.Piece && (clean.Contains("position", StringComparison.OrdinalIgnoreCase) || clean.Contains("place", StringComparison.OrdinalIgnoreCase) || clean.Contains("piece", StringComparison.OrdinalIgnoreCase))) target = i;
            else if (f.FieldKind == ArgumentFieldKind.Cap && clean.Contains("cap", StringComparison.OrdinalIgnoreCase)) target = i;
            else if (f.FieldKind == ArgumentFieldKind.Orbit && clean.Contains("orbit", StringComparison.OrdinalIgnoreCase)) target = i;
            else if (f.FieldKind == ArgumentFieldKind.File && (clean.Contains("file", StringComparison.OrdinalIgnoreCase) || clean.Contains("path", StringComparison.OrdinalIgnoreCase))) target = i;
            else if (f.FieldKind == ArgumentFieldKind.Number && (clean.Contains("number", StringComparison.OrdinalIgnoreCase) || clean.Contains("step", StringComparison.OrdinalIgnoreCase))) target = i;
        }
        if (target < 0) target = Fields.Count - 1;
        errors[target] = clean;
        ActiveField = target;
    }

    public string CallPreview()
    {
        // An empty field before a filled one still wants its word.
        string[] filled = values.Take(Array.FindLastIndex(values, v => v.Trim().Length > 0) + 1).Select(v => v.Trim() is { Length: > 0 } word ? word : "\u2026").ToArray();
        string? arg = filled.Length == 0 ? null : RecordingCall.Is(Row.Command) && RecordingCall.Of(Row.Command, filled) is { } rec ? rec.Argument : string.Join(CallLine.Join, filled);
        return CallLine.Echo(Row.Command, arg);
    }
}
