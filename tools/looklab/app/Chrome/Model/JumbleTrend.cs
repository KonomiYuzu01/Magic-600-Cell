using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The pieces of a state by their height (ADR-D02.22).
public sealed record TrendHeights(long N2, long N4, long N6, long Above6);

// The state after one step since Jumble went on. Step is the journal's own number, and it is what a row is known by: one state may
// stand at several steps. A number that is not worked out yet is null, never 0.
public sealed record TrendRow(long Step, long? N, TrendHeights? Heights)
{
    public bool Known => N != null && Heights != null;
    public long? Of(TrendMeasure measure) => measure switch
    {
        TrendMeasure.N => N, TrendMeasure.Height2 => Heights?.N2, TrendMeasure.Height4 => Heights?.N4, TrendMeasure.Height6 => Heights?.N6, _ => Heights?.Above6,
    };
    // The row in words, for its tip and for a reader of the screen.
    public string Words => FormattableString.Invariant($"Step {Step}: ") + (N is long n ? "N " + LiveJumble.N(n) : "N not known yet") + (Heights is { } h
        ? $" · height 2: {LiveJumble.N(h.N2)} · height 4: {LiveJumble.N(h.N4)} · height 6: {LiveJumble.N(h.N6)} · above 6: {LiveJumble.N(h.Above6)}" : " · heights not known yet");
}

public enum TrendMeasure { N, Height2, Height4, Height6, Above6 }

// What one measure does in one column: its first and last value, its least and its most, and whether a value is missing in it.
public readonly record struct TrendStretch(long? First, long? Last, long? Least, long? Most, bool Missing);

// One column of the thinned line: the rows From to To, both included, and the five measures in the order of TrendMeasure.
public sealed record TrendColumn(int From, int To, IReadOnlyList<TrendStretch> Measures)
{
    public TrendStretch this[TrendMeasure measure] => Measures[(int)measure];
}

// N and the pieces by height after every step since Jumble went on (ADR-D02.22). The host gives the line page by page. The way to a
// step is one and the same for ever, so its numbers stay true: after a commit, an undo or "Go here" the model keeps the steps that
// are still on the way and asks only for the rest. Until the first page has shown which ones those are, the line is Behind: it is the
// line of an earlier state and is drawn as one that waits.
public sealed class JumbleTrend
{
    public const int PageRows = 500;
    private readonly List<TrendRow> rows = new();
    private readonly int size;
    // The row whose place on the new way is being looked for, and how far the next look goes back. Null once it is found.
    private int? looking;
    private int back;
    // The step after which the next page begins, while the list of steps is not whole.
    private long? cursor;
    private long version;
    private (long Version, int Width, IReadOnlyList<TrendColumn> Columns) thinned = (-1, 0, Array.Empty<TrendColumn>());

    // `size` is the number of rows in a page, at most 1,000.
    public JumbleTrend(int size = PageRows) { this.size = size; }

    public JumbleHead? At { get; private set; }
    public IReadOnlyList<TrendRow> Rows => rows;
    public bool Behind => looking != null;
    // Every step is there with every number, and they are of the state on the screen.
    public bool Whole => At != null && Why == null && looking == null && cursor == null && rows.All(row => row.Known);
    // Why the line does not go on at this state.
    public string? Why { get; private set; }
    public long? ChosenStep { get; private set; }
    public TrendRow? Chosen => ChosenStep is long step && Find(step) is >= 0 and var at ? rows[at] : null;
    public event Action? Changed;

    // The jumbled state on the screen. Another solve, or no jumbled state, takes the line away.
    public void Stand(JumbleHead? at)
    {
        if (At == at) return;
        bool same = at != null && At?.Opening == at.Opening;
        (At, Why, cursor) = (at, null, null);
        if (!same) { rows.Clear(); ChosenStep = null; }
        if (at == null) looking = null;
        else if (rows.Count == 0) (looking, cursor) = (null, 0);
        else (looking, back) = (rows.Count - 1, 1);
        News();
    }

    // Once a frame: one page. True when the line is another one now.
    public bool Follow(Func<string, string?> observe)
    {
        if (At is not { } at || Why != null) return false;
        long after;
        if (looking is int held) after = Before(held);
        else if (cursor is long next) after = next;
        // The host counts the newest step first, so the page that ends with the newest missing number is asked for.
        else if (rows.FindLastIndex(row => !row.Known) is >= 0 and var open) after = Before(Math.Max(0, open - size + 1));
        else return false;
        HostAnswer answer = HostAnswer.Ask(observe, FormattableString.Invariant($"{{\"kind\":\"trend\",\"after_step\":{after},\"limit\":{size}}}"), "trend", at, null);
        switch (answer.Says)
        {
            case HostSays.Wait: return false;
            case HostSays.Off:
                // The host has no jumbled state here, or not yet: nothing is shown, and the question goes on.
                if (rows.Count == 0) return false;
                rows.Clear(); (looking, cursor, ChosenStep) = (null, 0, null); News();
                return true;
            case HostSays.End: return Stop(answer.Why!);
        }
        TrendRow[] page; long? more;
        try { (page, more) = Read(answer.Result, at, after); }
        catch (Exception wrong) when (HostAnswer.Unreadable(wrong)) { return Stop(HostAnswer.Broken.Why!); }
        if (answer.Whole && page.Any(row => !row.Known)) return Stop(HostAnswer.Broken.Why!);
        return Take(page, more, after);
    }

    private long Before(int at) => at == 0 ? 0 : rows[at - 1].Step;

    // No line of an earlier state stays when the present one has none.
    private bool Stop(string why)
    {
        if (looking != null) { rows.Clear(); ChosenStep = null; }
        (looking, cursor, Why) = (null, null, why);
        News();
        return true;
    }

    private bool Take(TrendRow[] page, long? more, long after)
    {
        if (looking is int held && held > 0 && (page.Length == 0 || page[0].Step != rows[held].Step))
        {
            // The held step is not on this way. Look further back, twice as far each time.
            (looking, back) = (Math.Max(0, held - back), back * 2);
            return false;
        }
        int from = rows.FindIndex(row => row.Step > after);
        if (from < 0) from = rows.Count;
        TrendRow[] had = rows.Skip(from).ToArray();
        bool listed = looking == null && cursor == null;
        if (listed && (page.Length == 0 || !had.Take(page.Length).Select(row => row.Step).SequenceEqual(page.Select(row => row.Step))))
        {
            // The list of steps is not the one that the host has: begin again.
            (looking, back) = (rows.Count - 1, 1);
            News();
            return true;
        }
        // A number that was there stays there: the state after a step never becomes another one.
        var known = had.ToDictionary(row => row.Step);
        TrendRow[] fresh = page.Select(row => known.TryGetValue(row.Step, out TrendRow? old) && !row.Known ? new TrendRow(row.Step, row.N ?? old.N, row.Heights ?? old.Heights) : row).ToArray();
        bool news = looking != null || cursor != null || !fresh.SequenceEqual(had.Take(fresh.Length));
        if (!news) return false;
        if (!listed) { rows.RemoveRange(from, rows.Count - from); rows.AddRange(fresh); cursor = more; }
        else for (int i = 0; i < fresh.Length; i++) rows[from + i] = fresh[i];
        looking = null;
        if (cursor == null && ChosenStep is long step && Find(step) < 0) ChosenStep = null;
        News();
        return true;
    }

    private static (TrendRow[] Rows, long? Next) Read(JsonElement result, JumbleHead at, long after)
    {
        if (result.GetProperty("kind").GetString() != "trend" || result.GetProperty("head").GetString() != at.Digest) throw new FormatException("the page is of another state");
        long last = after;
        TrendRow[] page = result.GetProperty("steps").EnumerateArray().Select(row =>
        {
            if (row.GetArrayLength() != 3) throw new FormatException("a row has a step, N and the heights");
            long step = row[0].GetInt64();
            if (step <= last) throw new FormatException("the steps do not go forward");
            last = step;
            JsonElement h = row[2];
            if (h.ValueKind != JsonValueKind.Null && h.GetArrayLength() != 4) throw new FormatException("a row has four heights");
            return new TrendRow(step, row[1].ValueKind == JsonValueKind.Null ? null : row[1].GetInt64(),
                h.ValueKind == JsonValueKind.Null ? null : new TrendHeights(h[0].GetInt64(), h[1].GetInt64(), h[2].GetInt64(), h[3].GetInt64()));
        }).ToArray();
        JsonElement next = result.GetProperty("next");
        if (next.ValueKind == JsonValueKind.Null) return (page, null);
        return page.Length > 0 && next.GetInt64() == last ? (page, last) : throw new FormatException("the next page does not begin after the last row");
    }

    private void News() { version++; Safe.Raise(Changed); }

    private int Find(long step)
    {
        (int low, int high) = (0, rows.Count - 1);
        while (low <= high)
        {
            int middle = (low + high) / 2;
            if (rows[middle].Step == step) return middle;
            if (rows[middle].Step < step) low = middle + 1; else high = middle - 1;
        }
        return -1;
    }

    // The largest N that is known since Jumble went on, for the end of the gauge's scale.
    public long? Largest => rows.Max(row => row.N);

    // The step under a point of a line `width` wide, every step as wide as the next one.
    public TrendRow? Under(double x, double width) => rows.Count == 0 || !double.IsFinite(x) || !(width > 0) ? null
        : rows[Math.Clamp((int)Math.Floor(x / width * rows.Count), 0, rows.Count - 1)];

    public void Choose(long? step, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        long? next = step is long at && Find(at) >= 0 ? at : null;
        if (next == ChosenStep) return;
        ChosenStep = next; Safe.Raise(Changed);
    }

    // The arrows: along the steps, and no further than the ends. Without a chosen step they begin at the newest one.
    public void Move(int by, UserEvent asked)
    {
        if (rows.Count == 0) return;
        int at = ChosenStep is long step ? Find(step) : -1;
        Choose(rows[at < 0 ? rows.Count - 1 : Math.Clamp(at + by, 0, rows.Count - 1)].Step, asked);
    }

    // The line in at most `width` columns. Each column keeps the least and the most of N and of each height, so no peak is lost.
    public IReadOnlyList<TrendColumn> Thin(int width)
    {
        if (width <= 0 || rows.Count == 0) return Array.Empty<TrendColumn>();
        if ((thinned.Version, thinned.Width) == (version, width)) return thinned.Columns;
        int count = Math.Min(width, rows.Count);
        var columns = new TrendColumn[count];
        for (int c = 0; c < count; c++)
        {
            int from = (int)((long)c * rows.Count / count), to = (int)((long)(c + 1) * rows.Count / count) - 1;
            columns[c] = new TrendColumn(from, to, Enum.GetValues<TrendMeasure>().Select(measure => Stretch(from, to, measure)).ToArray());
        }
        thinned = (version, width, columns);
        return columns;
    }

    private TrendStretch Stretch(int from, int to, TrendMeasure measure)
    {
        (long? least, long? most, bool missing) = (null, null, false);
        for (int i = from; i <= to; i++)
        {
            if (rows[i].Of(measure) is not long value) { missing = true; continue; }
            least = least is long low ? Math.Min(low, value) : value;
            most = most is long high ? Math.Max(high, value) : value;
        }
        return new(rows[from].Of(measure), rows[to].Of(measure), least, most, missing);
    }

    // What the line's part says beside the line, or null where it says nothing.
    public string? Line => At == null ? LiveJumble.Off + "." : Why != null ? "The line of N does not go on: " + Why + "."
        : Behind ? "The line of the step before is shown until this one is there." : rows.Count == 0 ? cursor == null ? "No step since Jumble went on." : "Not known yet." : Whole ? null : "Some steps are not known yet.";
}
