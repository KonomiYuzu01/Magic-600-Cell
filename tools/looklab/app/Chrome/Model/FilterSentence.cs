using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// Which pieces are shown, as one sentence (owner, 31 December 2026, Q12.4; ADR-D01.46): "Show unsolved pieces of O33 near C58, the
// rest faint". Each condition is one word of the filter's language, and all of them hold together. The sentence is written as the
// filter's text, which the host counts, and is read back from it; a text that has another form stands as it is.

/// <summary>One condition: a state of the pieces, or a place by a cell (from 0). Kind is the filter's own word.</summary>
public readonly record struct FilterCondition(string Kind, int Cell = 0, int Layer = 0, bool Not = false)
{
    public static readonly IReadOnlyList<(string Kind, string Said)> States = Array.AsReadOnly(new[]
        { ("unsolved", "unsolved"), ("solved", "solved"), ("position_wrong", "misplaced"), ("orientation_wrong", "misoriented"), ("protected", "protected") });
    public static readonly IReadOnlyList<(string Kind, string Said)> Places = Array.AsReadOnly(new[]
        { ("cell", "on {0}"), ("adjacent", "near {0}"), ("cap_of", "in the cap of {0}"), ("home_cell", "at home on {0}"), (InLayer, "in layer {1} around {0}") });
    public const string InLayer = "layer";

    public bool Place => IsPlace(Kind);
    public static bool IsPlace(string kind) => Places.Any(one => one.Kind == kind);

    public string Text => (Not ? "!" : "") + Kind + (Kind == InLayer ? $"({CapNaming.Cell(Cell)}, L{Layer.ToString(CultureInfo.InvariantCulture)})" : Place ? $"({CapNaming.Cell(Cell)})" : "");

    public string Said
    {
        get
        {
            string kind = Kind;
            return (Not ? "not " : "") + string.Format(CultureInfo.InvariantCulture, States.Concat(Places).First(one => one.Kind == kind).Said, Place ? CapNaming.Cell(Cell) : "", Layer);
        }
    }

    public static FilterCondition? Read(string text)
    {
        Match read = Regex.Match(text, @"^(!?)([a-z_]+)(?:\((C[0-9]+)(?:, L([0-9]{1,2}))?\))?$");
        string kind = read.Groups[2].Value; int? cell = CapNaming.Typed(read.Groups[3].Value);
        if (!read.Success || !States.Concat(Places).Any(one => one.Kind == kind) || IsPlace(kind) != (cell != null) || (kind == InLayer) != read.Groups[4].Success) return null;
        return new FilterCondition(kind, cell ?? 0, read.Groups[4].Success ? int.Parse(read.Groups[4].Value, CultureInfo.InvariantCulture) : 0, read.Groups[1].Length > 0);
    }
}

/// <summary>The sentence. Its words are numbered: which pieces, of which orbits, where, and what was added with "and". Other is a
/// filter that these words do not say, as its text.</summary>
public sealed record FilterSentence(FilterCondition? Which, IReadOnlyList<int> Orbits, FilterCondition? Where, IReadOnlyList<FilterCondition> More, string? Other = null)
{
    public const int WhichWord = 0, OrbitsWord = 1, WhereWord = 2, AndWord = 3, MostAnds = 4, RestWord = AndWord + MostAnds;
    public static readonly FilterSentence All = new(null, Array.Empty<int>(), null, Array.Empty<FilterCondition>());

    public string Text
    {
        get
        {
            if (Other != null) return Other;
            string[] conditions = new[] { Which, Where }.OfType<FilterCondition>().Concat(More).Select(one => one.Text).ToArray();
            string orbits = string.Join(" | ", Orbits.Select(OrbitAtlas.Name));
            if (Orbits.Count > 1 && conditions.Length > 0) orbits = "(" + orbits + ")";
            return string.Join(" & ", (Orbits.Count > 0 ? new[] { orbits } : Array.Empty<string>()).Concat(conditions)) is { Length: > 0 } text ? text : "all";
        }
    }

    /// <summary>The sentence of a filter's text as the host writes it.</summary>
    public static FilterSentence Read(string text)
    {
        FilterSentence said = All, other = All with { Other = text };
        if (text == "all") return said;
        string[] parts = text.Split(" & ");
        foreach (string part in parts)
        {
            if (Regex.Match(part, @"^(\()?O[0-9]{2}(?: \| O[0-9]{2})*(?(1)\))$") is { Success: true } named)
            {
                int[] orbits = Regex.Matches(part, "[0-9]{2}").Select(one => int.Parse(one.Value, CultureInfo.InvariantCulture)).Order().ToArray();
                // Without brackets "or" ends weaker than "and", so the text means something else.
                if (said.Orbits.Count > 0 || orbits.Length > 1 && !named.Groups[1].Success && parts.Length > 1 || orbits[^1] >= SolveFilter.OrbitCount) return other;
                said = said with { Orbits = orbits };
            }
            else if (FilterCondition.Read(part) is not { } condition) return other;
            else if (!condition.Place && !condition.Not && said.Which == null) said = said with { Which = condition };
            else if (condition.Place && !condition.Not && said.Where == null) said = said with { Where = condition };
            else if (said.More.Count < MostAnds) said = said with { More = said.More.Append(condition).ToArray() };
            else return other;
        }
        return said;
    }

    /// <summary>Whether both say one filter, whatever the order of their words.</summary>
    public bool Is(FilterSentence other) => Read(Text).Text == Read(other.Text).Text;

    /// <summary>What one word says now.</summary>
    public string Word(int word) => word switch
    {
        WhichWord => Other != null ? "an expression" : Which?.Said ?? "all",
        OrbitsWord => Orbits.Count is 0 ? "every orbit" : Orbits.Count <= 3 ? string.Join(" or ", Orbits.Select(OrbitAtlas.Name)) : Orbits.Count.ToString(CultureInfo.InvariantCulture) + " orbits",
        WhereWord => Where?.Said ?? "anywhere",
        _ => At(word)?.Said ?? "",
    };

    /// <summary>The condition of one word, or null while it says none.</summary>
    public FilterCondition? At(int word) => word == WhichWord ? Which : word == WhereWord ? Where : word >= AndWord && word < AndWord + More.Count ? More[word - AndWord] : null;

    /// <summary>The sentence with another condition at a word, or without one there. After the last "and" it is one more.</summary>
    public FilterSentence With(int word, FilterCondition? condition)
    {
        if (Other != null) return All.With(Math.Min(word, AndWord), condition);
        if (word == WhichWord) return this with { Which = condition };
        if (word == WhereWord) return this with { Where = condition };
        List<FilterCondition> more = More.ToList(); int at = word - AndWord;
        if (at < 0 || at > more.Count || at == more.Count && (condition == null || at == MostAnds)) return this;
        if (at == more.Count) more.Add(condition!.Value); else if (condition is { } other) more[at] = other; else more.RemoveAt(at);
        return this with { More = more };
    }

    /// <summary>The sentence of one orbit, or with several, of the orbits with this one more or less.</summary>
    public FilterSentence Of(int orbit, bool several) => (Other != null ? All : this) is var said && !several ? said with { Orbits = new[] { orbit } }
        : said with { Orbits = (said.Orbits.Contains(orbit) ? said.Orbits.Where(one => one != orbit) : said.Orbits.Append(orbit)).Order().ToArray() };

    /// <summary>The sentence in one line, for the views' sign.</summary>
    public string Said => "Show " + (Other ?? Word(WhichWord) + " pieces of " + Word(OrbitsWord) + " " + Word(WhereWord)) + string.Concat(More.Select(one => " and " + one.Said));
}
