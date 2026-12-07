using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// ADR-D03 D13 (ADR-D03.38; ADR-D01.59; T4-Q2 (1); D03-E-08): the notebook column, a building block a script may
// arrange. It is not the default editor.
// - A cell is a declaration and a region of one module: a fn, view, command, contract or type declared in column 1
//   (6cs-1) with its lines, from the comment lines directly above its head to the last line before the next cell
//   that is not blank. Every line under the module's first cell is in exactly one cell or is a blank line between
//   two cells, so no line typed in a cell leaves the notebook. The lines above the first cell (the edition line,
//   the imports, the module's own comment) belong to no cell.
// - Each cell runs by its key: the run key while the cell has the focus, its Run button, or a key bound to its entry
//   point. A cell runs where its declaration is an entry point (an exported fn or command); any other declaration
//   is read and edited, and has no run.
// - Editing a cell replaces its region of the module and re-runs nothing: no run is asked for the cell or for any
//   other cell. The result of a run before the edit stays, and says that the cell was edited since.
// - While a cell is typed in, the cells are held as they are (Held): the module is split into its cells again only
//   when the cell is left, so a line break or a half-typed declaration never moves text out from under the caret.
// Left for K2: running a cell is the language runtime's.
public sealed record NotebookCell(string Program, string Name, string Declares, ScriptEntry? Entry, int First, int Head, int Last, string Text)
{
    public bool Runs => Entry != null;
    // What the cell's head says of its declaration: what a run may end in, or that it has no run.
    public string Kind => Entry is { } entry ? entry.Kind.ToString().ToLowerInvariant() : Declares + ", no run";
}

// A cell as the column shows it: its key, the state of a run that waits or failed, its result and the result's note.
public sealed record NotebookShown(NotebookCell Cell, string? Key, string? State, string? Result, string? Note);

// The host's widget (ADR-D01.30): a program arranges a notebook column in its panel.
public sealed record NotebookWidget(string Id, string Label, IReadOnlyList<NotebookShown> Cells) : PanelWidget(Id, Label);

public static class Notebook
{
    public const string RunVerb = "run", EditVerb = "edit", LeaveVerb = "leave";
    public const string EditedSince = "edited since this run", Before = "computed before: ";
    private static readonly Regex Head = new(@"^(?:export\s+)?(fn|view|command|contract|type)\s+([A-Za-z_][A-Za-z0-9_]*)", RegexOptions.Compiled);

    // The module's cells, in its order: each declaration in column 1 with its region.
    public static IReadOnlyList<NotebookCell> Cells(ScriptProgram module)
    {
        string[] lines = module.Source.Split('\n');
        IReadOnlyList<ScriptEntry> entries = module.Entries;
        var heads = new List<(int First, int At, Match Head)>();
        for (int i = 0; i < lines.Length; i++)
        {
            Match head = Head.Match(lines[i]);
            if (!head.Success) continue;
            int first = i;
            while (first > 0 && (heads.Count == 0 || first - 1 > heads[^1].At) && lines[first - 1].TrimStart().StartsWith('#')) first--;
            heads.Add((first, i, head));
        }
        var cells = new List<NotebookCell>();
        for (int k = 0; k < heads.Count; k++)
        {
            (int first, int at, Match head) = heads[k];
            int last = (k + 1 < heads.Count ? heads[k + 1].First : lines.Length) - 1;
            while (last > at && lines[last].Trim().Length == 0) last--;
            cells.Add(new NotebookCell(module.Id, head.Groups[2].Value, head.Groups[1].Value, entries.FirstOrDefault(entry => entry.Line == at + 1), first + 1, at + 1, last + 1,
                string.Join("\n", lines.Skip(first).Take(last - first + 1))));
        }
        return cells;
    }

    // The module with the cell's region replaced by the text, or null where the cell is no longer the module's
    // (its region moved or its text changed since the cell was read).
    public static string? Edit(string source, NotebookCell cell, string text)
    {
        string[] lines = source.Split('\n');
        if (cell.First < 1 || cell.Last > lines.Length || string.Join("\n", lines.Skip(cell.First - 1).Take(cell.Last - cell.First + 1)) != cell.Text) return null;
        return string.Join("\n", lines.Take(cell.First - 1).Concat(text.Split('\n')).Concat(lines.Skip(cell.Last)));
    }

    // The cells after an edit of the one at that place, held as they are: the edited cell keeps its place and its
    // declaration and takes the text, and the cells under it move by the lines it gained or lost.
    public static IReadOnlyList<NotebookCell> Held(IReadOnlyList<NotebookCell> cells, int at, string text)
    {
        NotebookCell cell = cells[at];
        int moved = text.Split('\n').Length - (cell.Last - cell.First + 1);
        return cells.Select((c, i) => i == at ? c with { Text = text, Last = c.Last + moved }
            : i > at ? c with { First = c.First + moved, Head = c.Head + moved, Last = c.Last + moved, Entry = c.Entry is { } entry ? entry with { Line = entry.Line + moved } : null }
            : c).ToArray();
    }

    // What a use of the column's widget tells the host, by the cell's place in the column: "run 1"; "edit 1" and the
    // cell's new text after a line break; "leave 1" when the cell typed in loses the focus.
    public static string RunWord(int at) => RunVerb + " " + at.ToString(System.Globalization.CultureInfo.InvariantCulture);
    public static string EditWord(int at, string text) => EditVerb + " " + at.ToString(System.Globalization.CultureInfo.InvariantCulture) + "\n" + text;
    public static string LeaveWord(int at) => LeaveVerb + " " + at.ToString(System.Globalization.CultureInfo.InvariantCulture);
    public static (string Verb, int At, string? Text) Read(string value)
    {
        int line = value.IndexOf('\n');
        string head = line >= 0 ? value.Substring(0, line) : value; int space = head.IndexOf(' ');
        return space >= 0 && int.TryParse(head.AsSpan(space + 1), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out int at)
            ? (head.Substring(0, space), at, line >= 0 ? value.Substring(line + 1) : null)
            : ("", -1, null);
    }

    // What a result says beside its value: that its cell was edited since the run, and what state change came since.
    public static string? Note(bool edited, string? since)
    {
        string?[] parts = { edited ? EditedSince : null, since != null ? Before + since : null };
        return parts.Any(part => part != null) ? string.Join(" \u00b7 ", parts.Where(part => part != null)) : null;
    }
    public static string ResultWords(NotebookShown shown) => shown.Result == null ? "" : "= " + shown.Result + (shown.Note != null ? " \u00b7 " + shown.Note : "");
}

// Each cell's text at its last run: an edit after it is told from the text alone, and asks for no run. Blank space at
// the ends of a cell is not its declaration's, so it is no edit.
public sealed class NotebookRuns
{
    private readonly Dictionary<string, string> ranAt = new(StringComparer.Ordinal);
    public void Ran(NotebookCell cell) { if (cell.Entry is { } entry) ranAt[entry.Command] = cell.Text.Trim(); }
    public bool EditedSince(NotebookCell cell) => cell.Entry is { } entry && ranAt.TryGetValue(entry.Command, out string? text) && text != cell.Text.Trim();
    public void Clear() => ranAt.Clear();
}
