using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// One place in a list that the solver presses. There: false once what stood there is gone.
public sealed record KeptRow(string Key, bool There);

// K2 A-03, A-04: the places of a list that the solver presses. Whatever order the newest answer has, a row that stays keeps its place, a row that
// came stands after all others, and a row that went leaves its place empty until nobody presses there (Sweep). So no press finds its neighbour.
public sealed class KeptRows
{
    private readonly List<string> places = new();
    private readonly HashSet<string> there = new(StringComparer.Ordinal);

    public IReadOnlyList<KeptRow> Rows => places.Select(key => new KeptRow(key, there.Contains(key))).ToArray();

    // Whether a place is empty.
    public bool Gaps => places.Count > there.Count;

    // What there is now, in the order of the answer.
    public void Follow(IEnumerable<string> now)
    {
        there.Clear();
        foreach (string key in now) if (there.Add(key) && !places.Contains(key)) places.Add(key);
    }

    // The empty places close up. Only while the pointer is on none of the rows and no button is down. The keys that went.
    public IReadOnlyList<string> Sweep()
    {
        string[] gone = places.Where(key => !there.Contains(key)).ToArray();
        places.RemoveAll(gone.Contains);
        return gone;
    }

    public void Clear() { places.Clear(); there.Clear(); }
}

// One line of the list of modules at its place. Key: what it is, whatever stands in it. Of: the module that a copy is for, or null.
public sealed record ModuleRow(string Key, ModuleLine Line, string? Of)
{
    // What stands there, with the module that a copy is for: the copy is no longer under it.
    public string Stands => string.Join(" · ", new[] { Of == null ? "" : "for " + Of, Line.Stands }.Where(part => part.Length > 0));

    // The presses by their columns: Open, Copy, and what changes something. A press has the same column in every row, also beside none.
    public const int Columns = 3;
    public static readonly IReadOnlyList<string>[] Words = { new[] { "Open" }, new[] { "Copy" }, new[] { "Use", "Built-in", "Remove", OwnLibrary.BackWord, OwnLibrary.WithdrawWord, OwnLibrary.ReadWord } };
    public static int Column(ModulePress press) => Array.FindIndex(Words, words => words.Contains(press.Word)) is >= 0 and var at ? at : Columns - 1;

    // Whether the other one shows and does the same.
    public bool Same(ModuleRow other) => (Key, Of, Line.Name, Line.Stands, Line.Why) == (other.Key, other.Of, other.Line.Name, other.Line.Stands, other.Line.Why)
        && Line.Presses.SequenceEqual(other.Line.Presses);
}

// The list of modules in the order in which it begins: the examples, the program's modules, and last what the solver adds to: the copies and the files that do not read.
// A copy stood under its module before, so that a new one moved every module below it.
public static class ModuleRows
{
    public static IReadOnlyList<ModuleRow> Of(IReadOnlyList<ModuleLine> samples, IReadOnlyList<ModuleLine> lines)
    {
        // In safe mode a module has nothing to press.
        static bool Module(ModuleLine line) => !line.Under && (line.Stands == "built-in" || line.Presses.Any(press => press.Module == line.Name));
        var rows = new List<ModuleRow>(); var keys = new HashSet<string>(StringComparer.Ordinal);
        void Add(string kind, ModuleLine line, string? of)
        {
            string key = kind + " " + line.Name;
            for (int twin = 2; !keys.Add(key); twin++) key = $"{kind} {line.Name} #{twin}";
            rows.Add(new ModuleRow(key, line, of));
        }
        foreach (ModuleLine line in samples) Add("example", line, null);
        foreach (ModuleLine line in lines.Where(Module)) Add("module", line, null);
        // A copy names its module in each press. A file that does not read has none.
        foreach (ModuleLine line in lines.Where(line => !Module(line))) Add("file", line, line.Presses.Select(press => press.Module).FirstOrDefault(of => of != null));
        return rows;
    }
}

// Where a mistake is in a text, in words: "1:2" says neither which of the two is the line nor that the name before it ended.
public static class TextWords
{
    public static string Place(int line, int column) => line <= 0 ? "" : column <= 0 ? $"line {line}" : $"line {line}, column {column}";
    // The place of a row of Problems. A row of the sample keeps its own form.
    public static string Place(Problem of) => of.At is not { } at ? $"{of.Source}:{of.Line}" : of.Line == 0 ? of.Source : $"{of.Source}, {Place(of.Line, at.Column)}";
}
