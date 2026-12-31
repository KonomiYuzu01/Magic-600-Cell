using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Which parts the window shows (ADR-D01.36, Q1.2): it starts small and grows. A part comes when it is first needed, with one line that says
// why, and stays from then on. What brings it is a fact of the program and never a judgement of the solve. One switch shows all parts at
// once. Nothing is refused because its part was not shown yet: a key, a row of the finder or a program that reaches it shows it.
public sealed class Needs
{
    private readonly Dictionary<string, PartNeed> needs = new(StringComparer.Ordinal);
    private readonly SortedSet<string> came = new(StringComparer.Ordinal);

    // The switch. It adds nothing to what came: off again, the window is as it was.
    public bool All { get; private set; }
    // A part came: which one, and its line.
    public event Action<string, string>? Came;
    public event Action? Changed;

    public void Put(string part, PartNeed need) => needs[part] = need;
    public void Put(IPart part) => Put(part.Id, part.Need);

    public bool Has(string part) => All || came.Contains(part) || needs.TryGetValue(part, out PartNeed? need) && need.First == null;

    // Whether the window leaves the part out for now. One that said nothing of when it comes waits for nothing: it must not be gone without a word.
    public bool Waits(string part) => needs.ContainsKey(part) && !Has(part);

    // Something happened in the solve. Told twice, it brings a part once.
    public void Happened(in SolveEvent of)
    {
        SolveKind kind = of.Kind;
        Bring(needs.Where(one => one.Value.First == kind).Select(one => one.Key).ToArray());
    }

    // A key, a row or a program reaches the part.
    public void Reach(string part) => Bring(new[] { part });

    private void Bring(IReadOnlyList<string> parts)
    {
        // What is there from the start, and what came before, comes no second time.
        string[] fresh = parts.Where(part => !came.Contains(part) && !(needs.TryGetValue(part, out PartNeed? need) && need.First == null)).ToArray();
        if (fresh.Length == 0) return;
        bool seen = All;
        foreach (string part in fresh) came.Add(part);
        if (!seen) foreach (string part in fresh) Safe.Raise(Came, part, needs.TryGetValue(part, out PartNeed? need) ? need.Why : "");
        Safe.Raise(Changed);
    }

    public void ShowAll(bool on) { if (All == on) return; All = on; Safe.Raise(Changed); }

    // What came, for the setting that keeps it over a restart. A name that this build does not know is kept: another one put it there.
    public string Store() => string.Join(' ', came);
    public void Restore(string? stored)
    {
        string[] names = (stored ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (came.SetEquals(names)) return;
        came.Clear(); came.UnionWith(names); Safe.Raise(Changed);
    }
}
