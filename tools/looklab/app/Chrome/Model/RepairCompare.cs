using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// The pieces of one state by height, and the largest height above 6; there is none where no piece is above 6.
public sealed record AfterHeights(long N2, long N4, long N6, long Above6, long? Largest)
{
    public string LargestText => Largest is long height ? LiveJumble.N(height) : "none";
}

// What the host says of a word: the numbers at the state on the screen and after the word (renderer/bridge/host/src/jumble/after.rs).
// Stay: the caps that are blocked before it and after it, by number. Cap: the pieces across the cap that was asked with the word.
public sealed record AfterNumbers(long NNow, long NThen, int BlockedNow, int BlockedThen, IReadOnlyList<int> Stay, (int Id, long Now, long Then)? Cap, AfterHeights Now, AfterHeights Then)
{
    public static AfterNumbers Read(JsonElement result, string digest)
    {
        if (result.GetProperty("kind").GetString() != "after" || result.GetProperty("head").GetString() != digest) throw new FormatException("the numbers are of another state");
        JsonElement n = result.GetProperty("n"), blocked = result.GetProperty("blocked"), cap = result.GetProperty("cap");
        int[] stay = blocked.GetProperty("stay").EnumerateArray().Select(c => c.GetInt32()).ToArray();
        if (stay.Any(c => c is < 0 or >= CapLayout.Caps)) throw new FormatException("a cap is 0 to 599");
        AfterHeights Side(string side)
        {
            JsonElement h = result.GetProperty("heights").GetProperty(side), largest = result.GetProperty("largest").GetProperty(side);
            if (h.GetArrayLength() != 3) throw new FormatException("the heights are 2, 4 and 6");
            long above = result.GetProperty("above_6").GetProperty(side).GetInt64();
            if (largest.ValueKind == JsonValueKind.Null != (above == 0)) throw new FormatException("the largest height goes with the pieces above 6");
            return new(h[0].GetInt64(), h[1].GetInt64(), h[2].GetInt64(), above, above == 0 ? null : largest.GetInt64());
        }
        return new(n.GetProperty("now").GetInt64(), n.GetProperty("then").GetInt64(), blocked.GetProperty("now").GetInt32(), blocked.GetProperty("then").GetInt32(), stay,
            cap.ValueKind == JsonValueKind.Null ? null : (cap.GetProperty("id").GetInt32(), cap.GetProperty("now").GetInt64(), cap.GetProperty("then").GetInt64()), Side("now"), Side("then"));
    }
}

// One word that the host is asked about, with its numbers or why there are none. It keeps the cap that it was asked with.
public sealed record AfterWord(IReadOnlyList<(int Cap, int Item)> Letters, int? Cap, AfterNumbers? Numbers = null, string? Why = null)
{
    public bool Waits => Numbers == null && Why == null;
    // "not known yet" while it is worked out, the reason where there will be none, null where the numbers are there.
    public string? Missing => Numbers != null ? null : Why == null ? RepairCompare.NotYet : "not known: " + Why;

    internal string Request()
    {
        using var buffer = new MemoryStream();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("kind", "after");
            json.WriteStartArray("letters");
            foreach ((int cap, int item) in Letters) TwistDial.WriteLetter(json, cap, item);
            json.WriteEndArray();
            if (Cap is int named) json.WriteNumber("cap", named); else json.WriteNull("cap");
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(buffer.ToArray());
    }
}

// A row of the repair list that stands beside others, with the cap and the state that its list was made for.
public sealed record CompareRow(int Cap, RepairRow Row, AfterWord Word)
{
    public IReadOnlyList<string> Turns => Row.Witness(Cap).Select(turn => PinnedMenu.Turn(turn.Cap, turn.Item)).ToArray();
    // The words of the row, each number with its name. None of them says which row to take.
    public IReadOnlyList<string> Cells => Word.Numbers is not { } n ? new[] { Word.Missing! } : new[]
    {
        $"N {LiveJumble.N(n.NNow)} → {LiveJumble.N(n.NThen)}",
        $"blocked caps {LiveJumble.N(n.BlockedNow)} → {LiveJumble.N(n.BlockedThen)}",
        "stay blocked: " + (n.Stay.Count == 0 ? "none" : string.Join(" ", n.Stay.Select(CapNaming.Cell))),
    };
}

// Up to three rows of the repair list side by side (ADR-D02.33), in the order in which the solver put them, and the numbers of the
// one preview for the gauges. Only these words are ever asked about: the list itself gets no numbers but its own ΔN. Nothing here
// stages a row, sums or orders anything. Another state takes the rows away.
public sealed class RepairCompare
{
    public const int Most = 3, Questions = 4;
    public const string NotYet = "not known yet", Full = "Three rows stand side by side: take one out first.", NoList = "The list has no rows to compare.",
        OldList = "This row belongs to a list of an earlier state.", NoRow = "This row is not in the list.";
    private readonly List<CompareRow> rows = new();

    public JumbleHead? At { get; private set; }
    public IReadOnlyList<CompareRow> Rows => rows;
    public AfterWord? Preview { get; private set; }
    public event Action? Changed;

    // The jumbled state on the screen. Every other one, also the same state at another step, takes the rows and the preview away.
    public void Stand(JumbleHead? at)
    {
        if (At == at) return;
        At = at; rows.Clear(); Preview = null;
        Safe.Raise(Changed);
    }

    // The solver asked for a new list at `cap`. The rows of another cap go; naming another cap alone takes nothing away.
    public void Listing(int cap)
    {
        if (rows.RemoveAll(row => row.Cap != cap) > 0) Safe.Raise(Changed);
    }

    public bool Holds(RepairListModel list, RepairRow row) => rows.Any(held => held.Cap == list.Cap && held.Row == row);

    // "Compare" on a row of the list: it is put beside the others, or taken out again. Null when it was done, else why not.
    public string? Press(RepairListModel list, RepairRow row, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (At is not { } at || list.Error != null) return NoList;
        if (list.InputDigest != at.Digest) return OldList;
        if (!list.Rows.Contains(row)) return NoRow;
        if (rows.RemoveAll(held => held.Cap == list.Cap && held.Row == row) == 0)
        {
            Listing(list.Cap);
            if (rows.Count >= Most) return Full;
            rows.Add(new CompareRow(list.Cap, row, new AfterWord(row.Witness(list.Cap), list.Cap)));
        }
        Safe.Raise(Changed);
        return null;
    }

    // The word of the one preview, and the cap that the solver named; null or an empty word where there is no preview.
    public void Show(IReadOnlyList<(int Cap, int Item)>? word, int? named)
    {
        AfterWord? next = word is { Count: > 0 } && At != null ? new AfterWord(word.ToArray(), named) : null;
        if (next == null ? Preview == null : Preview is { } had && had.Cap == named && had.Letters.SequenceEqual(next.Letters)) return;
        Preview = next; Safe.Raise(Changed);
    }

    // Once a frame: every word without an answer is asked for again, at most four, the preview at the end, because the host works out
    // the word first that was asked for last. rows: false while the rows are not on the screen; then only the preview is asked for. True when
    // there is something new.
    public bool Follow(Func<string, string?> observe, bool rows = true)
    {
        if (At is not { } at) return false;
        bool news = false;
        for (int i = 0; rows && i < this.rows.Count; i++)
            if (Ask(observe, this.rows[i].Word, at, this.rows[i].Row.DeltaN) is { } word) { this.rows[i] = this.rows[i] with { Word = word }; news = true; }
        if (Preview is { } shown && Ask(observe, shown, at, null) is { } answered) { Preview = answered; news = true; }
        if (news) Safe.Raise(Changed);
        return news;
    }

    // The word with its answer, or null while there is none. The answer does not repeat the word. So it is taken only from the call
    // that asked, and a row's change of N has to be the one that its list gives.
    private static AfterWord? Ask(Func<string, string?> observe, AfterWord word, JumbleHead at, long? change)
    {
        if (!word.Waits) return null;
        HostAnswer answer = HostAnswer.Ask(observe, word.Request(), "after", at, word.Cap);
        if (answer.Says is HostSays.Wait or HostSays.Off || answer is { Says: HostSays.Give, Whole: false }) return null;
        if (answer.Says == HostSays.End) return word with { Why = answer.Why };
        try
        {
            AfterNumbers numbers = AfterNumbers.Read(answer.Result, at.Digest);
            if (numbers.Cap?.Id != word.Cap || change is long by && numbers.NThen - numbers.NNow != by) return word with { Why = "the answer is not this word's" };
            return word with { Numbers = numbers };
        }
        catch (Exception wrong) when (HostAnswer.Unreadable(wrong)) { return word with { Why = HostAnswer.Broken.Why }; }
    }
}
