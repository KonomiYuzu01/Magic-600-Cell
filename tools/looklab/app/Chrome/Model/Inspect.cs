using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// Where a field's value comes from (ADR-D01.23); every field shows it.
public enum Provenance { Default, Theme, Session, Override, Script }

// One field of the inspector's field model. A fact is read-only text about the puzzle state; a number has a range,
// a step and a default, and may carry a live "=" binding whose stored form is the expression itself.
public sealed class InspectField
{
    public string Id { get; }
    public string Section { get; }
    public string Label { get; }
    public bool Essential { get; }
    public bool IsFact { get; }
    public string Fact { get; internal set; } = "";
    public double Min { get; }
    public double Max { get; }
    public double Step { get; }
    public double Default { get; internal set; }
    public double Value { get; internal set; }
    public string? Binding { get; internal set; }
    public Provenance Provenance { get; internal set; }
    // A choice field's named values: its value is the index of the one in force (ADR-D01.22's projection, frame).
    public IReadOnlyList<string>? Choices { get; internal init; }
    // What the field says beside its label for its value (ADR-D03.20: the state a class amount draws as), and the
    // tooltip that explains it; neither for most fields.
    public Func<double, string?>? Says { get; internal set; }
    public string? Tip { get; internal set; }
    public string? Note => IsFact ? null : Says?.Invoke(Value);

    internal InspectField(string id, string section, string label, string fact)
    { Id = id; Section = section; Label = label; IsFact = true; Fact = fact; }

    internal InspectField(string id, string section, string label, double min, double max, double step, double @default, double value, bool essential, Provenance provenance)
    { Id = id; Section = section; Label = label; Min = min; Max = max; Step = step; Default = @default; Value = value; Essential = essential; Provenance = provenance; }

    // Every value a field accepts lies on its grid (Min plus whole steps), and the display has the decimals that
    // grid needs, so a change of value is always a change of what the field shows.
    public int Decimals
    {
        get
        {
            for (int d = 0; d < 6; d++)
            {
                double scale = Math.Pow(10, d);
                if (Math.Abs(Step * scale - Math.Round(Step * scale)) < 1e-9 && Math.Abs(Min * scale - Math.Round(Min * scale)) < 1e-9) return d;
            }
            return 6;
        }
    }

    public string Display => IsFact ? Fact : Binding != null ? "= " + Binding : Choices is { } named ? named[(int)Math.Clamp(Math.Round(Value), 0, named.Count - 1)] : Value.ToString(Decimals == 0 ? "0" : "0." + new string('0', Decimals), CultureInfo.InvariantCulture);

    // The nearest value on the field's grid, within its range.
    internal double Snap(double value) => Math.Clamp(Min + Math.Round((value - Min) / Step) * Step, Min, Max);
}

// ADR-D02 B17: the session pick's identity and cell, with domain and height from a bound sample when available.
public sealed record PieceInspection(uint Id, uint Sticker, int? Cell, bool Jumble, (int Domain, string Key, int Height)? Sample)
{
    // The sticker by its cell in the solved puzzle, once the names are there; and the cell where it is now.
    public string Named => PlaceNames.Known((int)Id) != null ? "sticker " + CapNaming.Cell(PiecePlace.CellOf((int)Sticker)) : FormattableString.Invariant($"sticker {Sticker}");
    public string Where => InPreview ? "in a preview" : Cell is int cell ? "cell " + CapNaming.Cell(cell) : "off lattice";
    // ADR-D01.10: it was seen in a preview, where the cell under the pointer is not the one that the piece has in the puzzle.
    public bool InPreview { get; init; }
    public string Line
    {
        get
        {
            string line = (PlaceNames.Known((int)Id) ?? FormattableString.Invariant($"piece {Id}")) + " · " + Named + " · " + Where;
            if (!Jumble) return line;
            return line + (Sample is { } sample
                ? FormattableString.Invariant($"{(Observed ? "" : " · sample")} · domain {sample.Domain} · height {sample.Height}")
                : Why != null ? " · domain and height " + Why : Awaits ? " · draft · domain pending · height pending" : "") + (Turns is { } turns ? " · " + turns.Line : "");
        }
    }
    public string Summary => Jumble && Turns is { } turns
        ? $"Turn keys use held cap {CapNaming.Cell(turns.Held)} · Picked cap {CapNaming.Cell(turns.Cap)} · " + Line : Line;
    // ADR-D02.21: the exact domain id stays on the control that copies it.
    public string Tip => Jumble && Sample is { } known ? Summary + "\nDomain key: " + (known.Key.Length > 12 ? known.Key[..12] + "…" : known.Key) : Summary;
    // K2: whether a sample's domain and height may still come. In a live solve none does, and the line does not name them.
    public bool Awaits { get; init; } = true;
    // K2 P7: whether the domain and the height are the open solve's, and why they are not there, or null.
    public bool Observed { get; init; }
    public string? Why { get; init; }
    // K2 P4-03: what the turns of the cell's cap would do now, by the host.
    public CapTurns? Turns { get; init; }
}

// The two inspector tiers read this one model (ADR-D01.22): the strip shows the selection and the Essential
// preview parameters, the docked inspector shows every field in three fixed sections. Neither tier commits.
public sealed class InspectorModel
{
    public const string Selection = "Selection", View = "View", Preview = "Preview";
    public static readonly IReadOnlyList<string> Sections = Array.AsReadOnly(new[] { Selection, View, Preview });
    public const int EssentialCap = 6;
    public int SelectionCount { get; private set; }
    public string SelectionKind { get; private set; } = "nothing";
    public PieceInspection? Piece { get; private set; }
    public IReadOnlyList<InspectField> Fields => fields;
    public IEnumerable<InspectField> Essentials => fields.Where(f => f.Essential).Take(EssentialCap);
    // The list of fields changed; a field's value changed in place; the solver edited a field.
    public event Action? Changed;
    public event Action<InspectField>? Updated;
    public event Action<InspectField>? Edited;
    private readonly List<InspectField> fields = new();
    // The value ladder (ADR-D01.23): a notch is a hundred, ten or one of the field's steps, never finer than the
    // step. Each field remembers its rung, and both tiers read the same one.
    public static readonly IReadOnlyList<double> Rungs = Array.AsReadOnly(new[] { 100d, 10d, 1d });
    private readonly Dictionary<string, int> rungs = new(StringComparer.Ordinal);
    public int Rung(string id) => rungs.TryGetValue(id, out int rung) ? rung : Rungs.Count - 1;
    // What the docked inspector holds beyond the strip.
    public int Beyond => fields.Count - Essentials.Count();
    // The View section's scope (revision 6, Q3): the scopes the host offers (Both only when its views share their
    // values) and the one in force; ViewFields reads it.
    public ViewScope Scope { get; private set; } = ViewScope.Both;
    public IReadOnlyList<ViewScope> Scopes { get; private set; } = new[] { ViewScope.Both };
    public event Action<ViewScope>? ScopeChanged;

    public void OfferScopes(IReadOnlyList<ViewScope> scopes)
    {
        if (scopes.Count == 0 || scopes[0] != ViewScope.Both || scopes.Distinct().Count() != scopes.Count) throw J.Error("scope", "Both first, each scope once");
        Scopes = scopes.ToArray(); if (!Scopes.Contains(Scope)) Scope = ViewScope.Both;
        Safe.Raise(Changed);
    }

    public bool SetScope(ViewScope scope)
    {
        if (scope == Scope || !Scopes.Contains(scope)) return false;
        Scope = scope; Safe.Raise(ScopeChanged, scope); Safe.Raise(Changed);
        return true;
    }

    public InspectField this[string id] => fields.FirstOrDefault(f => f.Id == id) ?? throw J.Error(id, "unknown field");

    public void Select(int count, string kind) { Piece = null; SelectionCount = count; SelectionKind = kind; Safe.Raise(Changed); }

    // ADR-D02 B17: a live click replaces or clears Tier 1's read-only piece line.
    public void SelectPiece(PieceInspection? piece)
    {
        if (piece == Piece) return;
        Piece = piece; SelectionCount = piece == null ? 0 : 1; SelectionKind = piece == null ? "nothing" : "piece";
        Safe.Raise(Changed);
    }

    public void AddFact(string id, string label, string fact) => Add(new InspectField(id, Selection, label, fact));

    public InspectField AddNumber(string section, string id, string label, double min, double max, double step, double @default, double value,
        bool essential = false, Provenance provenance = Provenance.Default)
    {
        if (section != View && section != Preview) throw J.Error(id, "a number belongs to View or Preview; puzzle state is read-only");
        if (!(min < max) || !(step > 0) || @default < min || @default > max || value < min || value > max) throw J.Error(id, "range, step, default or value is not valid");
        var field = new InspectField(id, section, label, min, max, step, @default, value, essential, provenance); Add(field);
        return field;
    }

    // A choice among named values, for View or Preview: its value is the index of the named value in force.
    public InspectField AddChoice(string section, string id, string label, IReadOnlyList<string> choices, int @default, int value, bool essential = false, Provenance provenance = Provenance.Default)
    {
        if (choices.Count < 2 || choices.Distinct(StringComparer.Ordinal).Count() != choices.Count) throw J.Error(id, "a choice needs two or more distinct names");
        if (section != View && section != Preview) throw J.Error(id, "a choice belongs to View or Preview; puzzle state is read-only");
        if (@default < 0 || @default >= choices.Count || value < 0 || value >= choices.Count) throw J.Error(id, "default or value is not one of the choices");
        var field = new InspectField(id, section, label, 0, choices.Count - 1, 1, @default, value, essential, provenance) { Choices = choices.ToArray() }; Add(field);
        return field;
    }

    private void Add(InspectField field)
    {
        if (fields.Any(f => f.Id == field.Id)) throw J.Error(field.Id, "duplicate field");
        fields.Add(field); Safe.Raise(Changed);
    }

    /// <summary>D4 (D03-P-30): sets a Selection fact's label and words, adding it when it is not there.</summary>
    public void SetFact(string id, string label, string fact)
    {
        var field = new InspectField(id, Selection, label, fact);
        int at = fields.FindIndex(f => f.Id == id);
        if (at >= 0) fields[at] = field; else fields.Add(field);
        Safe.Raise(Changed);
    }

    /// <summary>D4: removes one fact, if it is there.</summary>
    public void RemoveFact(string id) { if (fields.RemoveAll(f => f.Id == id) > 0) Safe.Raise(Changed); }

    // Removes the fields of a section, for parameters that follow what is staged.
    public void Clear(string section) { if (fields.RemoveAll(f => f.Section == section) > 0) Safe.Raise(Changed); }

    // The host shows another view's value and default in a field (the View scope changed); it is not an edit.
    public void Rebase(string id, double value, double @default, Provenance provenance)
    {
        InspectField field = this[id];
        if (field.IsFact) return;
        double first = Math.Clamp(@default, field.Min, field.Max);
        if (field.Value == value && field.Default == first && field.Provenance == provenance) return;
        field.Default = first; field.Value = Math.Clamp(value, field.Min, field.Max); field.Provenance = provenance; Safe.Raise(Updated, field);
    }

    // The host reports a value that changed elsewhere; it is not an edit.
    public void Sync(string id, double value, Provenance provenance)
    {
        InspectField field = this[id];
        if (field.Value == value && field.Provenance == provenance) return;
        field.Value = Math.Clamp(value, field.Min, field.Max); field.Provenance = provenance; Safe.Raise(Updated, field);
    }

    public bool Set(string id, double value)
    {
        InspectField field = this[id];
        if (field.IsFact || !double.IsFinite(value)) return false;
        double snapped = field.Snap(value);
        if (snapped == field.Value && field.Binding == null) return false;
        field.Value = snapped; field.Binding = null; field.Provenance = snapped == field.Default ? Provenance.Default : Provenance.Session;
        Safe.Raise(Updated, field); Safe.Raise(Edited, field);
        return true;
    }

    // The value ladder: whole steps of the field's step, ten times coarser on request, never finer than the step.
    // The result lies on the field's grid like a typed value, so its display always shows the change.
    public bool Nudge(string id, int steps, double scale = 1)
    {
        InspectField field = this[id];
        if (field.IsFact || steps == 0 || !(scale >= 1)) return false;
        double to = field.Snap(field.Value + steps * field.Step * scale);
        if (to == field.Value) return false;
        field.Value = to; field.Binding = null; field.Provenance = to == field.Default ? Provenance.Default : Provenance.Session;
        Safe.Raise(Updated, field); Safe.Raise(Edited, field);
        return true;
    }

    // Up the ladder is coarser. Changing the rung is not an edit.
    public bool Climb(string id, int by)
    {
        InspectField field = this[id];
        int to = Math.Clamp(Rung(id) + by, 0, Rungs.Count - 1);
        if (field.IsFact || to == Rung(id)) return false;
        rungs[id] = to; Safe.Raise(Updated, field);
        return true;
    }

    public bool Step(string id, int notches) => Nudge(id, notches, Rungs[Rung(id)]);

    // How many numbers of a section are away from their defaults, and one reset for all of them.
    public int Away(string section) => fields.Count(f => f.Section == section && !f.IsFact && (f.Binding != null || f.Value != f.Default));
    public int ResetSection(string section) => fields.Where(f => f.Section == section).ToArray().Count(f => Reset(f.Id));

    public bool Reset(string id)
    {
        InspectField field = this[id];
        if (field.IsFact || (field.Value == field.Default && field.Binding == null)) return false;
        field.Value = field.Default; field.Binding = null; field.Provenance = Provenance.Default;
        Safe.Raise(Updated, field); Safe.Raise(Edited, field);
        return true;
    }

    // A typed value: a number, or "=" and a .6cs expression that stays a live binding. Returns why it was refused.
    public string? Enter(string id, string text)
    {
        InspectField field = this[id];
        if (field.IsFact) return "puzzle state is read-only";
        text = text.Trim();
        if (text.StartsWith('='))
        {
            string expression = text.Substring(1).Trim();
            if (expression.Length == 0) return "an expression follows the = sign";
            field.Binding = expression; field.Provenance = Provenance.Script;
            Safe.Raise(Updated, field); Safe.Raise(Edited, field);
            return null;
        }
        if (field.Choices is { } named)
        {
            int at = named.ToList().FindIndex(c => string.Equals(c, text, StringComparison.OrdinalIgnoreCase));
            if (at < 0) return "expected one of " + string.Join(", ", named);
            Set(id, at);
            return null;
        }
        if (!double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out double value) || !double.IsFinite(value)) return "expected a number, or = and an expression";
        if (value < field.Min || value > field.Max) return $"outside {field.Min.ToString(CultureInfo.InvariantCulture)}..{field.Max.ToString(CultureInfo.InvariantCulture)}";
        Set(id, value);
        return null;
    }

    // Live bindings are stored as their expressions, never as values (ADR-D01.23).
    public string Store() => string.Join("\n", fields.Where(f => f.Binding != null).OrderBy(f => f.Id, StringComparer.Ordinal).Select(f => f.Id + "=" + f.Binding));

    public void Restore(string stored)
    {
        foreach (string line in stored.Split('\n', StringSplitOptions.RemoveEmptyEntries))
        {
            int cut = line.IndexOf('=');
            if (cut <= 0 || fields.FirstOrDefault(f => f.Id == line.Substring(0, cut) && !f.IsFact) is not { } field) continue;
            field.Binding = line.Substring(cut + 1); field.Provenance = Provenance.Script; Safe.Raise(Updated, field);
        }
    }
}

public enum Severity { Error, Warning, Info }

// One row of Problems: repeats of the same report are merged into a count (ADR-D01.27).
public sealed record Problem(int Id, Severity Severity, string Text, string Source, int Line, string? Element, int Count)
{
    // K2 gap package 11: where a row about an open text of the session is. Null: a failure of the program, or a row of the sample.
    public TextPlace? At { get; init; }
    // The line that a press goes to, or 0: in a text that changed since its check only where the row says so.
    public int Lands => At is { } at && (at.Dim || at.Digest == at.Of.Digest) ? Line : 0;
}

// K2 gap package 11: the document that a row is about, the digest of the bytes that it was found in, its column, counted from 1, and its
// code in the language's list of errors. Dim: the text has other bytes by now.
public sealed record TextPlace(Document Of, string Digest, int Column, bool Dim, string? Code);

// K2 gap package 11: what the Console says of one run of a program. What the run left is plain text: each of its lines is a result, so none is
// taken for a word of the window, and a sign that would steer the drawing is only a mark. A run has at most as many lines as the
// Console keeps, so its head stays above them.
public static class RunLines
{
    public const int Longest = 1000;
    private const int Room = FeedbackModel.ConsoleKept - 3;

    public static IReadOnlyList<string> Of(string? document, string entry, ulong job, string? output, string end, bool failed, long cut = 0)
    {
        string[] left = Left(output); int gone = Math.Max(0, left.Length - Room + (cut > 0 ? 1 : 0));
        var lines = new List<string> { Shown("run of " + (document == null ? "" : document + " · ") + entry + FormattableString.Invariant($" · job {job}")) };
        if (cut > 0) lines.Add("shortened: " + SolveHistory.Counted(cut, "byte") + " of its output are gone");
        if (gone > 0) lines.Add("not shown: " + SolveHistory.Counted(gone, "earlier line"));
        lines.AddRange(left.Skip(gone).Select(line => ConsoleRows.Write(ConsoleKind.Result, Shown(line))));
        lines.Add(ConsoleRows.Write(failed ? ConsoleKind.Error : ConsoleKind.Echo, Shown("ended: " + end)));
        return lines;
    }

    // A text, and each text of a list of them, by its lines; any other value as the program wrote it; none where nothing was returned.
    private static string[] Left(string? output)
    {
        string[] texts = { (output ?? "").TrimEnd('\n') };
        try
        {
            using JsonDocument json = JsonDocument.Parse(texts[0]); JsonElement value = json.RootElement;
            if (value.ValueKind == JsonValueKind.Null) return Array.Empty<string>();
            if (value.ValueKind == JsonValueKind.String) texts[0] = value.GetString()!;
            else if (value.ValueKind == JsonValueKind.Array && value.GetArrayLength() > 0 && value.EnumerateArray().All(one => one.ValueKind == JsonValueKind.String))
                texts = value.EnumerateArray().Select(one => one.GetString()!).ToArray();
        }
        catch (JsonException) { if (texts[0].Length == 0) return Array.Empty<string>(); }
        return texts.SelectMany(text => text.Replace("\r\n", "\n", StringComparison.Ordinal).Split('\n')).ToArray();
    }

    /// <summary>One line of a program's text as a label can draw it: without steering signs, and cut where it is too long.</summary>
    public static string Shown(string line, int longest = Longest)
    {
        int cut = line.Length <= longest ? line.Length : char.IsHighSurrogate(line[longest - 1]) ? longest - 1 : longest;
        string plain = string.Concat(line.Take(cut).Select(sign => sign != '\t' && char.GetUnicodeCategory(sign) is UnicodeCategory.Control or UnicodeCategory.Format
            or UnicodeCategory.LineSeparator or UnicodeCategory.ParagraphSeparator ? '\uFFFD' : sign));
        return cut == line.Length ? plain : plain + " … " + SolveHistory.Counted(line.Length - cut, "more character");
    }
}

// K2 gap package 11: how far the Console has the ends of the runs, by the numbers that the host gives them in one solve (m6h_program_ends). The next look
// asks for those after Last. Each end is said once, in the host's order, and where numbers are missing, how many ends the host does not have any more.
public sealed class RunEnds
{
    public ulong Session { get; private set; }
    public ulong Last { get; private set; }
    // For each line of the last look, the value of the run whose result it shows, or null (FeedbackModel.Log).
    public IReadOnlyList<RunLeft?> Left { get; private set; } = Array.Empty<RunLeft?>();
    // Jobs whose error/refusal was already reported by the last Read (so EditorPanel.Shown does not log them twice).
    public IReadOnlyList<ulong> RefusedJobs { get; private set; } = Array.Empty<ulong>();

    public IReadOnlyList<string> Read(string answer)
    {
        using JsonDocument json = JsonDocument.Parse(answer); ulong session = json.RootElement.GetProperty("session").GetUInt64(); var lines = new List<string>(); var values = new List<RunLeft?>(); var refused = new List<ulong>();
        if (session != Session) (Session, Last) = (session, 0);
        foreach (JsonElement end in json.RootElement.GetProperty("ends").EnumerateArray())
        {
            string? Of(string name) => end.GetProperty(name).GetString();
            ulong number = end.GetProperty("number").GetUInt64(); if (number <= Last) continue;
            if (number - Last > 1) lines.Add("not shown: " + SolveHistory.Counted((long)(number - Last - 1), "earlier run"));
            Last = number; string? code = Of("code");
            if (code != null) refused.Add(end.GetProperty("job").GetUInt64());
            // K2: a run that a control of the script started and that drew is on the panel: a line for each turn would push the others out.
            if (code == null && Of("type") == "Unit" && end.TryGetProperty("control", out JsonElement control) && control.GetBoolean() && Of("status") == "completed") continue;
            values.AddRange(new RunLeft?[lines.Count - values.Count]);
            lines.AddRange(RunLines.Of(Of("script") ?? DocumentSet.UntitledScript(Of("document")), $"tool.{Of("module")}.{Of("entry")}", end.GetProperty("job").GetUInt64(), Of("output"),
                (code == null ? Of("status")! : $"{code}: {Of("detail")}") + Shares(end), code != null, end.GetProperty("cut").GetInt64()));
            var left = new RunLeft(Of("output") ?? "", Of("type"), end.GetProperty("cut").GetInt64());
            values.AddRange(lines.Skip(values.Count).Select(line => ConsoleRows.Read(line).Kind == ConsoleKind.Result ? left : null));
        }
        Left = values;
        RefusedJobs = refused;
        return lines;
    }

    // How often the solver let the run go on at a limit (Q9.7): a repeat needs as many shares of steps.
    private static string Shares(JsonElement end) => !end.TryGetProperty("shares", out JsonElement given) ? "" : string.Concat(new[] { "steps", "time" }.Select(of =>
        given.GetProperty(of).GetInt64() is > 0 and var n ? $" · {SolveHistory.Counted(n, "more share")} of {of}" : ""));
}

// K2 P1: a host's job is Stopping from the ask of its stop until the host answers, and Unknown when nothing says how it ended.
public enum TaskState { Running, Ok, Failed, Cancelled, Stopping, Unknown }

/// <summary>
/// ADR-D03 D4 (D03-P-30, part): what a real pick and a chosen rail cell put in the inspector's Selection facts in
/// sample mode, in words the screen already has: a pick's cell and sticker as PieceInspection.Line spells them, under the
/// facts' own labels (Cells, Sticker slots); a rail cell's orbit catalogue entry as the rail's tip spells it, under a
/// fact labelled with the orbit's name. "Chosen by" keeps its words. Provisional: K2 wires the library's orbit_catalogue.
/// </summary>
public static class PickFacts
{
    public const string Cells = "selection.cells", Slots = "selection.slots", Orbit = "selection.orbit";
    public const string Source = "selection.source", CurrentTwist = "the current twist", NoTwist = "no twist yet";

    /// <summary>The acceptance run of 8 December 2026 (A15): "Chosen by the current twist" stood with no move made.
    /// The source's words are the current twist only while the history holds an applied twist.</summary>
    public static string SourceOf(MoveHistory moves) =>
        moves.Entries.Take(Math.Clamp(moves.Cursor, 0, moves.Entries.Count)).Sum(entry => entry.Moves.Count) - moves.Inner > 0 ? CurrentTwist : NoTwist;

    /// <summary>The Cells and Sticker slots facts' words for a pick, or null for no pick.</summary>
    public static (string Cells, string Slots)? Of(PieceInspection? piece) => piece is null ? null
        : (piece.Where, piece.Named);
}

// ADR-D03 D5 (D03-P-41, D03-P-35): the rows of a long list that are built, and the room left above and below them, so
// the list scrolls as if every row were there (ADR-D01.33's virtualised lists; VirtualRows gives the range).
public static class FeedbackWindow
{
    /// <summary>The rows Problems builds when it has this many: all of them up to <see cref="Built"/>; beyond, the
    /// rows in view (with VirtualRows' spare rows) and the height of the rows above and below them.</summary>
    public const int Built = 60;

    public static (int First, int Count, double Above, double Below) Of(int rows, double rowHeight, double offset, double view)
    {
        if (rows <= Built || rowHeight <= 0) return (0, Math.Max(0, rows), 0, 0);
        (int first, int count) = VirtualRows.Range(rows, rowHeight, offset, view);
        return (first, count, first * rowHeight, (rows - first - count) * rowHeight);
    }

    /// <summary>Where a long list scrolls to show the row with this id, or null when the list is short (every row is
    /// built) or does not hold it (Find Last Error, D5).</summary>
    public static int? Offset(IReadOnlyList<int> ids, int id, double rowHeight)
    {
        int at = ids.ToList().IndexOf(id);
        return ids.Count > Built && at >= 0 && rowHeight > 0 ? (int)(at * rowHeight) : null;
    }
}

// ADR-D03 D5 (D03-P-35, ADR-D01.27): the status flash when a long task ends, once for each task.
public static class TaskFlash
{
    public static string Words(TaskItem task) => $"Task {task.State.ToString().ToLowerInvariant()}: {task.Name}";
}

public sealed record TaskItem(int Id, string Name, string Origin, bool ReadsState, double Progress, TaskState State);

// What the bottom panel indexes (ADR-D01.25 to ADR-D01.27): problems, console lines and tasks. The product fills
// it from the runtime process; the chrome draws it and asks for cancels.
public sealed class FeedbackModel
{
    public const int ConsoleKept = 500;
    public IReadOnlyList<Problem> Problems => problems;
    public IReadOnlyList<string> Console => console;
    public IReadOnlyList<TaskItem> Tasks => tasks;
    public ISet<Severity> Hidden { get; } = new HashSet<Severity>();
    public event Action? Changed;
    // A task ended: the status flash (ADR-D01.27).
    public event Action<TaskItem>? Ended;
    private readonly List<Problem> problems = new();
    private readonly List<string> console = new();
    private readonly List<TaskItem> tasks = new();
    private int next = 1;

    public int Count(Severity severity) => problems.Where(p => p.Severity == severity).Sum(p => p.Count);
    public IEnumerable<Problem> Shown => problems.Where(p => !Hidden.Contains(p.Severity));
    public Problem? LastError => problems.LastOrDefault(p => p.Severity == Severity.Error);
    public int Running => tasks.Count(t => t.State == TaskState.Running);

    public Problem Report(Severity severity, string text, string source, int line, string? element = null)
    {
        int at = problems.FindIndex(p => p.At == null && p.Severity == severity && p.Text == text && p.Source == source && p.Line == line);
        Problem problem = at >= 0 ? problems[at] with { Count = problems[at].Count + 1 } : new Problem(next++, severity, text, source, line, element, 1);
        if (at >= 0) problems.RemoveAt(at);
        problems.Add(problem); Safe.Raise(Changed);
        return problem;
    }

    /// <summary>K2 gap package 11: the rows of the open texts (DocumentSet.Rows), the first on top. They take the place of the texts' rows of before, in
    /// one change and only where one differs, and of no other row: a failure of the program stays. A row that stays keeps its number.</summary>
    public void Texts(IReadOnlyList<Problem> rows)
    {
        Problem[] before = problems.Where(p => p.At != null).ToArray();
        Dictionary<Problem, int> known = before.ToDictionary(p => p with { Id = 0 }, p => p.Id);
        Problem[] now = rows.Distinct().Reverse().Select(p => p with { Id = known.TryGetValue(p, out int id) ? id : next++ }).ToArray();
        if (now.SequenceEqual(before)) return;
        problems.RemoveAll(p => p.At != null); problems.AddRange(now); Safe.Raise(Changed);
    }

    public void ClearSource(string source) { if (problems.RemoveAll(p => p.Source == source) > 0) Safe.Raise(Changed); }

    public void Filter(Severity severity, bool shown) { if (shown ? Hidden.Remove(severity) : Hidden.Add(severity)) Safe.Raise(Changed); }

    /// <summary>D-F4: how many lines were ever logged, kept or not, so a reader can take the lines since its last read.</summary>
    public long Logged { get; private set; }
    // K2 gap package 11: how many of them went for newer ones.
    public long Gone => Logged - console.Count;

    /// <summary>D-F4: the echo rows (ConsoleRows' unprefixed kind: the commands and actions the window echoed) logged
    /// after <paramref name="seen"/> lines, of those still kept, and the new count to pass next time.</summary>
    public (IReadOnlyList<string> Lines, long Seen) EchoedSince(long seen)
    {
        int fresh = (int)Math.Clamp(Logged - seen, 0, console.Count);
        string[] lines = console.Skip(console.Count - fresh).Select(ConsoleRows.Read).Where(row => row.Kind == ConsoleKind.Echo)
            .Select(row => row.Text).Where(text => text.Trim().Length > 0).ToArray();
        return (lines, Logged);
    }

    public void Log(string line) => Log(new[] { line });

    // K2 gap package 11: several lines are one change, so the panel draws once for them. values: for each line, the value of the run whose result it shows.
    // did: the receipt that the line is of.
    public void Log(IReadOnlyCollection<string> lines, IReadOnlyList<RunLeft?>? values = null, CommandReceipt? did = null)
    {
        if (lines.Count == 0) return;
        console.AddRange(lines); left.AddRange(values ?? new RunLeft?[lines.Count]); Logged += lines.Count;
        string now = Clock?.Invoke() ?? ""; beside.AddRange(lines.Select(_ => (now, (string?)null, opening, did)));
        int gone = Math.Max(0, console.Count - ConsoleKept); console.RemoveRange(0, gone); left.RemoveRange(0, gone); beside.RemoveRange(0, gone);
        // The newest value stays, however long it is.
        int kept = 0; foreach (RunLeft one in left.OfType<RunLeft>().Reverse().Distinct()) { if (kept > 0 && kept + one.Length > LeftKept) one.Drop(); kept += one.Length; }
        Safe.Raise(Changed);
    }

    // The owner's answer of 31 December 2026 (Q3.4), the record: when a line came, what the frame said with it, the opening that it is of
    // and the receipt behind it.
    public Func<string>? Clock { get; set; }
    private readonly List<(string Time, string? Said, string? Opening, CommandReceipt? Did)> beside = new();
    public (string Time, string? Said) Beside(int at) => (beside[at].Time, beside[at].Said);
    // The opening of the solve that the window has, or null while it has none. What a row did is of its own opening alone. Openings
    // grows with each other one, so that the rows are drawn again.
    private string? opening;
    public int Openings { get; private set; }
    // A line by its number in all that was logged, or null once it went.
    public int? At(long number) => number > Gone && number <= Logged ? (int)(number - Gone) - 1 : null;
    public bool Stands(long number) => At(number) is int at && beside[at].Opening == opening;
    public CommandReceipt? Did(long number) => At(number) is int at ? beside[at].Did : null;
    // Grows when the newest line gets words, so that its row is drawn again.
    public int Reworded { get; private set; }

    // What the frame said in the step whose lines came after the first `since` ones. Words that a line has already are no second
    // row, and news of the one command that has just run stands on its row.
    public void Notice(string text, bool warns, long since)
    {
        string said = string.Join(" ", text.Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries));
        int fresh = (int)Math.Clamp(Logged - since, 0, console.Count);
        if (said.Length == 0 || console.TakeLast(fresh).Any(line => ConsoleRows.Read(line).Text is var text && (text == said || text.EndsWith(": " + said, StringComparison.Ordinal)))) return;
        // A drag says one thing many times: that is one row in a second.
        if (Clock != null && console.Count > 0 && ConsoleRows.Read(console[^1]).Text == said && beside[^1].Time == Clock()) return;
        if (warns || fresh != 1 || beside[^1].Said != null || ConsoleRows.Read(console[^1]).Kind is not (ConsoleKind.Echo or ConsoleKind.Typed)) { Log(ConsoleRows.Write(warns ? ConsoleKind.Warning : ConsoleKind.Notice, said)); return; }
        beside[^1] = beside[^1] with { Said = said }; Reworded++; Safe.Raise(Changed);
    }

    // The lines of the steps that an undo takes back, by their numbers in all that was logged, the newest last; 0 is a step without a line.
    private readonly List<long> steps = new();
    public long Undoable => steps.Count > 0 ? steps[^1] : 0;
    // A receipt of the session with the line that it gives the record, or null: no solve is open any more.
    public void Followed(CommandReceipt? receipt, string? line = null)
    {
        long before = Undoable; string? of = receipt == null ? null : receipt.Opening.Length > 0 ? receipt.Opening : receipt.Session + " " + receipt.Epoch;
        bool other = of != opening; if (other) { opening = of; Openings++; }
        if (other || receipt is not { Opens: false }) steps.Clear();
        if (receipt is { Opens: false, Changed: HistoryChange.Mechanical })
        {
            if (receipt is { Way: HistoryWay.Undo, Steps: 1 }) { if (steps.Count > 0) steps.RemoveAt(steps.Count - 1); }
            else if (receipt.Way is HistoryWay.Step or HistoryWay.Redo && receipt.Steps <= 1) steps.Add(line == null ? 0 : Logged + 1);
            else steps.Clear();
        }
        if (steps.Count > ConsoleKept) steps.RemoveAt(0);
        if (line != null) Log(new[] { line }, null, receipt); else if (other || Undoable != before) Safe.Raise(Changed);
    }

    // K2: the value of the run whose result line <paramref name="at"/> of the Console shows, or null, and whether that is the first line of it.
    // The newest values are kept, LeftKept characters in all.
    public const int LeftKept = 4 << 20;
    private readonly List<RunLeft?> left = new();
    public RunLeft? Left(int at) => left[at];
    public bool Leads(int at) => left[at] is { } one && (at == 0 || left[at - 1] != one);

    public TaskItem Start(string name, string origin, bool readsState)
    {
        var task = new TaskItem(next++, name, origin, readsState, 0, TaskState.Running);
        tasks.Add(task); Safe.Raise(Changed);
        return task;
    }

    private bool Replace(int id, Func<TaskItem, TaskItem> change, bool ended)
    {
        int at = tasks.FindIndex(t => t.Id == id && t.State is TaskState.Running or TaskState.Stopping);
        if (at < 0) return false;
        if (ended && Armed == id) Armed = null;
        tasks[at] = change(tasks[at]); Safe.Raise(Changed);
        if (ended) Safe.Raise(Ended, tasks[at]);
        return true;
    }

    // ADR-D03 A11 (ADR-D03.53): the running job a first Esc armed for stopping, or null. Arming stops nothing, and a job
    // that ends lets its arm go. ArmsFirst is the host's rule: Esc arms and then stops (EscArm) rather than cancel at once.
    public int? Armed { get; private set; }
    public bool ArmsFirst { get; set; }
    public bool Arm(int id)
    {
        if (!tasks.Any(t => t.Id == id && t.State == TaskState.Running)) return false;
        if (Armed != id) { Armed = id; Safe.Raise(Changed); }
        return true;
    }
    public void Disarm() { if (Armed == null) return; Armed = null; Safe.Raise(Changed); }

    public bool Progress(int id, double progress) => Replace(id, t => t with { Progress = Math.Clamp(progress, 0, 1) }, false);
    public bool Finish(int id, bool ok) => Replace(id, t => t with { Progress = ok ? 1 : t.Progress, State = ok ? TaskState.Ok : TaskState.Failed }, true);
    public bool Cancel(int id) => Asks == null ? End(id, TaskState.Cancelled) : AskStop(id);
    public bool End(int id, TaskState state) => Replace(id, t => t with { State = state, Progress = state == TaskState.Ok ? 1 : t.Progress }, true);

    // K2 P1: the jobs of a host that ends them itself. A cancel asks it for the stop, once, and the task is stopping until
    // the host ends it (End) or does not take the stop (Resume). Null: a cancel ends the task here, as in the sample.
    public Action<TaskItem>? Asks { get; set; }
    private bool AskStop(int id)
    {
        if (tasks.FirstOrDefault(t => t.Id == id) is not { State: TaskState.Running or TaskState.Stopping } task) return false;
        if (task.State == TaskState.Stopping) return true;
        if (Armed == id) Armed = null;
        Replace(id, t => t with { State = TaskState.Stopping }, false);
        Safe.Raise(Asks, task);
        return true;
    }
    public bool Resume(int id) => Tasks.Any(t => t.Id == id && t.State == TaskState.Stopping) && Replace(id, t => t with { State = TaskState.Running }, false);

    // Esc cancels the task started last.
    public bool CancelLatest() => tasks.LastOrDefault(t => t.State == TaskState.Running) is { } task && Cancel(task.Id);

    // ADR-D03 D7 (ADR-D03.54; T5-Q10 (1); run finding: a stopped job could not be run again): a stopped job can be asked
    // again. The host that starts the jobs of an origin says how one is run again (Reruns); a cancelled job of such an
    // origin offers Rerun on its Tasks row, once. Running it again starts a new job through its host, and the stopped
    // one stays in the list as it ended. Nothing runs again by itself.
    public const string RerunWord = "Rerun", RerunTip = "Run this stopped job again";
    public IDictionary<string, Action<TaskItem>> Reruns { get; } = new Dictionary<string, Action<TaskItem>>(StringComparer.Ordinal);
    private readonly HashSet<int> asked = new();
    public bool CanRerun(TaskItem task) => task.State == TaskState.Cancelled && Reruns.ContainsKey(task.Origin) && !asked.Contains(task.Id);
    public bool Rerun(int id)
    {
        TaskItem? task = tasks.FirstOrDefault(t => t.Id == id);
        if (task == null || !CanRerun(task)) return false;
        asked.Add(id); Reruns[task.Origin](task); Safe.Raise(Changed);
        return true;
    }

    // A commit changed the state: every running task that reads it is cancelled (ADR-D01.26).
    public int StateChanged()
    {
        int[] reading = tasks.Where(t => t.State == TaskState.Running && t.ReadsState).Select(t => t.Id).ToArray();
        foreach (int id in reading) Cancel(id);
        return reading.Length;
    }
}
