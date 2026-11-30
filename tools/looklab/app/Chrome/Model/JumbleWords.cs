using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D02 build step B25: word flows and signatures (ADR-D02.29, .31).

// One named part of a stored word: its letters and the digests of the states before and after it.
public sealed record WordPart(string Name, IReadOnlyList<Letter> Letters, string InputDigest, string OutputDigest);

// A stored word with named spans, shown folded in word order with expanded lengths (ADR-D02.31).
public sealed record WordTree(string Name, string Alphabet, IReadOnlyList<WordPart> Parts)
{
    public long ExpandedLength => Parts.Sum(p => (long)p.Letters.Count);

    // The folded tree: the word's line, then each part's in word order, each with its expanded length.
    public IReadOnlyList<string> Folded() =>
        new[] { Name + " · " + JumbleWords.Twists(ExpandedLength) }.Concat(Parts.Select(p => "  " + p.Name + " · " + JumbleWords.Twists(p.Letters.Count))).ToArray();

    // The sample's stored word (seed7001-words.json): its parts in word order, each checked to follow the one before.
    public static WordTree Read(string json)
    {
        using JsonDocument document = JsonDocument.Parse(json);
        JsonElement root = document.RootElement;
        var parts = root.GetProperty("parts").EnumerateArray().Select(p => new WordPart(
            p.GetProperty("name").GetString()!,
            p.GetProperty("letters").EnumerateArray().Select(l => new Letter(l[0].GetInt32(), l[1].GetInt32())).ToArray(),
            p.GetProperty("input_digest").GetString()!, p.GetProperty("output_digest").GetString()!)).ToArray();
        for (int i = 1; i < parts.Length; i++)
            if (parts[i].InputDigest != parts[i - 1].OutputDigest) throw new FormatException(parts[i].Name + " does not start where " + parts[i - 1].Name + " ends");
        return new WordTree(root.GetProperty("name").GetString()!, root.GetProperty("alphabet").GetString()!, parts);
    }
}

public static class JumbleWords
{
    // X3's bound on a long word's playback, a labelled placeholder until X3 measures it ([data: X3]).
    public const long LongWordBound = 10_000;
    public const string LongWordBoundLabel = "placeholder bound, until X3 measures it";
    public const string Crossing = "On the lattice, ν = 0: labels pass to 600-cell-Full";

    public static string Twists(long n) => n.ToString("N0", CultureInfo.InvariantCulture) + (n == 1 ? " twist" : " twists");

    // The commit bar's line: the word's exact expanded length with its alphabet.
    public static string LengthLine(long length, string alphabet) => Twists(length) + " · alphabet " + alphabet;

    // The crossing sentence, shown only with the reachability that makes it true: the word ends on the lattice with
    // ν = 0, and a verified reachability result for that state says it is reachable (D02-11: a separate input, never
    // the numerical condition again).
    public static string? CrossingSentence(bool endsOnLatticeAtNuZero, bool reachabilityVerified) =>
        endsOnLatticeAtNuZero && reachabilityVerified ? Crossing : null;
}

// One orbit's residual classes in a saved state, as the rail reads them (OrbitResidual); null is unknown.
public sealed record SavedResidual(int? NotHome, int? WrongBuffer, int? Orientation, int? UnknownFrames)
{
    public static readonly SavedResidual Home = new(0, 0, 0, 0);
}

// A verified reachability result for a state: whether it is reachable in 600-cell-Full, and the evidence that says so.
public sealed record Reachability(bool Reachable, string Evidence);

// The state after a played part, from the samples: N, whether it is on the lattice, and its ν row there; with the
// evidence the Word panel's two claims need, each null while none is known (D02-10, D02-11): the saved state's residual
// classes by orbit id, for the log tab's levels, and a verified reachability result, for the crossing sentence.
public readonly record struct WordState(long N, bool OnLattice, IReadOnlyList<int>? Nu, IReadOnlyList<SavedResidual>? Residuals = null,
    Reachability? Reach = null)
{
    // The samples' solved state digest (make_d02_samples.py SOLVED): every piece at its home pose.
    public const string SolvedDigest = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    public const string SolvedEvidence = "the solved state, by the empty word";

    // A sample state's totals.json. The totals carry no residual classes and no reachability record, so the only
    // evidence they give is the solved digest: there every orbit is exactly solved and the state is reachable by the
    // empty word. At any other state both stay unknown.
    public static WordState Read(string totals)
    {
        using JsonDocument document = JsonDocument.Parse(totals);
        JsonElement root = document.RootElement, nu = root.GetProperty("nu");
        bool on = nu.GetProperty("result").GetString() != "undefined";
        long n = root.GetProperty("N").GetInt64();
        int[]? row = on ? nu.GetProperty("nu").EnumerateArray().Select(v => v.GetInt32()).ToArray() : null;
        bool solved = on && n == 0 && root.TryGetProperty("digest", out JsonElement digest) && digest.ValueKind == JsonValueKind.String
            && digest.GetString() == SolvedDigest;
        return new WordState(n, on, row, solved ? Enumerable.Repeat(SavedResidual.Home, OrbitAtlas.Count).ToArray() : null,
            solved ? new Reachability(true, SolvedEvidence) : null);
    }
}

// The Word panel's lines that follow the state the playback stands at (D02-10, D02-11), so the panel claims nothing
// its inputs do not carry.
public static class WordLines
{
    // The saved state's 35 rail cells by the rail's own rule (OrbitRailModel.Cells) in the rail's order; null while its
    // residual classes are unknown. A saved state has no working orbit.
    public static IReadOnlyList<RailCell>? SavedCells(IReadOnlyList<SavedResidual>? residuals, OrbitAtlas atlas, bool byId)
    {
        if (residuals == null) return null;
        if (residuals.Count != OrbitAtlas.Count) throw new ArgumentException("a saved state has one residual per orbit, 35");
        var saved = new SolvingState("saved", "saved", atlas, -1, 0);
        for (int o = 0; o < OrbitAtlas.Count; o++)
        {
            OrbitResidual r = saved.Residuals[o];
            (r.NotHome, r.WrongBuffer, r.Orientation, r.UnknownFrames) = (residuals[o].NotHome, residuals[o].WrongBuffer, residuals[o].Orientation, residuals[o].UnknownFrames);
        }
        return OrbitRailModel.Cells(saved, byId);
    }

    // The log tab's line: its mark from the saved state's residuals by the rail's rule (unavailable without them, or
    // without the atlas the rule reads), in the rail's order.
    public static string Log(WordState? at, OrbitAtlas? atlas, bool byId) => at is { } s
        ? "Log tab: " + LogTabMark.Of(s.N, s.OnLattice, atlas == null ? null : SavedCells(s.Residuals, atlas, byId)).Line()
        : "";

    // The crossing sentence: on the lattice at N = 0 with ν = 0, and a verified reachability result that says the
    // state is reachable, named beside it; without that result, nothing.
    public static string Crossing(WordState? at)
    {
        bool crosses = at is { OnLattice: true, N: 0, Nu: { } nu } && nu.All(v => v == 0);
        Reachability? reach = at?.Reach;
        return JumbleWords.CrossingSentence(crosses, reach is { Reachable: true }) is { } sentence ? sentence + " (reachable: " + reach!.Evidence + ")" : "";
    }
}

// Playback of a stored word (ADR-D02.31): by part, and twist by twist inside an opened part. Above the long-word bound
// it shows numerals only, never the letters.
public sealed class WordPlayback
{
    public WordTree Tree { get; }
    // How many parts are played, and inside the opened part how many of its twists.
    public int Done { get; private set; }
    public int Twist { get; private set; }
    public bool Opened { get; private set; }
    public event Action? Changed;

    public WordPlayback(WordTree tree) { Tree = tree; }

    public int Parts => Tree.Parts.Count;
    public bool ShowsLetters => Tree.ExpandedLength <= JumbleWords.LongWordBound;
    private int PartLength => Tree.Parts[Done].Letters.Count;

    // Opens the next part for twist-by-twist playback; a played-out word opens nothing.
    public bool Open() { if (Opened || Done >= Parts) return false; Opened = true; Twist = 0; Safe.Raise(Changed); return true; }

    // One step forward: a whole part, or one twist of the opened part; its last twist closes it as played.
    public bool Forward()
    {
        if (Done >= Parts) return false;
        if (!Opened) { Done++; Safe.Raise(Changed); return true; }
        Twist++;
        if (Twist >= PartLength) { Opened = false; Twist = 0; Done++; }
        Safe.Raise(Changed);
        return true;
    }

    // One step back: a whole part, or one twist of the opened part; at its first twist it closes unplayed.
    public bool Back()
    {
        if (Opened) { if (Twist > 0) Twist--; else Opened = false; Safe.Raise(Changed); return true; }
        if (Done == 0) return false;
        Done--; Safe.Raise(Changed); return true;
    }

    // "part j of p", and inside an opened part "part j of p, twist k of n".
    public string Counter()
    {
        string part = "part " + (Opened ? Done + 1 : Done).ToString(CultureInfo.InvariantCulture) + " of " + Parts.ToString(CultureInfo.InvariantCulture);
        return Opened ? part + ", twist " + Twist.ToString(CultureInfo.InvariantCulture) + " of " + PartLength.ToString(CultureInfo.InvariantCulture) : part;
    }

    // The letters of the opened part as far as played, or null above the bound (numerals only).
    public IReadOnlyList<Letter>? Shown() => !ShowsLetters ? null : Opened ? Tree.Parts[Done].Letters.Take(Twist).ToArray() : Array.Empty<Letter>();

    // The state digest the playback stands at: the last played part's output, or the word's start.
    public string Digest => Done == 0 ? Tree.Parts[0].InputDigest : Tree.Parts[Done - 1].OutputDigest;
}

// A word's signature (ADR-D02.29): a lattice-to-lattice word shows its static 35-slot signature and its ν row, from
// the build's data; a word that leaves the lattice shows the undefined numeral in its slots, with its exact length and
// alphabet.
public sealed record WordSignature(IReadOnlyList<Numeral> Slots, IReadOnlyList<int>? NuRow, long Length, string Alphabet)
{
    public const int SlotCount = 35;

    public static WordSignature Of(bool startsOnLattice, bool endsOnLattice, IReadOnlyList<long>? slots, IReadOnlyList<int>? nuRow, long length, string alphabet)
    {
        if (!startsOnLattice || !endsOnLattice)
            return new WordSignature(Enumerable.Repeat(Numeral.Undefined, SlotCount).ToArray(), null, length, alphabet);
        if (slots != null && slots.Count != SlotCount) throw new ArgumentException("a signature has 35 slots");
        // Data the build has not shipped yet is pending, never zero.
        var shown = slots?.Select(Numeral.Of).ToArray() ?? Enumerable.Repeat(Numeral.Pending, SlotCount).ToArray();
        return new WordSignature(shown, nuRow, length, alphabet);
    }

    public bool Defined => Slots.All(s => s.Kind != NumeralKind.Undefined);

    public string Line() => (Defined ? "35 slots" + (NuRow == null ? "" : " · ν row of " + NuRow.Count.ToString(CultureInfo.InvariantCulture)) : "35 slots undefined (the word leaves the lattice)")
        + " · " + JumbleWords.LengthLine(Length, Alphabet);
}

// A Jumble-on log tab (ADR-D02.29, with ADR-D01.83 as revision 6's R-1 amends it): saved at N = 0 on the lattice, 35
// ticks in the rail's order, each the orbit's residual level in the saved state drawn exactly as the rail draws it
// (the rail's own cells, OrbitRailModel.Cells), a solved orbit showing the solved mark instead of a tick; without the
// saved state's residuals, the unavailable state, never ticks read from ν; otherwise the undefined band with N.
public sealed record LogTabMark(IReadOnlyList<RailCell>? Ticks, long N, bool Unavailable = false)
{
    public const string UnavailableLine = "N = 0 · residual levels unavailable (no residuals for the saved state)";

    public static LogTabMark Of(long n, bool onLattice, IReadOnlyList<RailCell>? railCells)
    {
        if (n != 0 || !onLattice) return new LogTabMark(null, n);
        if (railCells == null) return new LogTabMark(null, 0, true);
        if (railCells.Count != OrbitAtlas.Count) throw new ArgumentException("a log's signature has 35 ticks, one per rail cell");
        return new LogTabMark(railCells, 0);
    }

    public string Line() => Unavailable ? UnavailableLine
        : Ticks is { } t
            ? (t.All(c => c.Solved) ? "N = 0 · no residual ticks" : "N = 0 · residual levels in rail order: " + string.Join(" ", t.Select(Tick)))
            : "undefined band · N " + N.ToString("N0", CultureInfo.InvariantCulture);

    // One tick in words: the solved mark, the level the rail draws as a length, or unknown (the rail's hatch).
    private static string Tick(RailCell c) => c.Id + " " + (c.Solved ? "solved" : c.Level is double level ? level.ToString("0.###", CultureInfo.InvariantCulture) : "unknown");
}
