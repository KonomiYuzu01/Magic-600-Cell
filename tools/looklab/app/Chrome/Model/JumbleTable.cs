using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The turns of the one preview that stands, as its result names them (value.letters, preview.rs). Null where the result is of another
// preview, of another state, hidden (a scramble names no turn), or of turns that are not of the menu.
public static class PreviewTurns
{
    public static IReadOnlyList<(int Cap, int Item)>? Read(string answer, ulong id, string digest)
    {
        try
        {
            using JsonDocument document = JsonDocument.Parse(answer);
            JsonElement root = document.RootElement, value = root.GetProperty("value");
            if (root.GetProperty("stale").GetBoolean() || value.GetProperty("id").GetUInt64() != id || value.GetProperty("base").GetString() != digest) return null;
            if (!value.TryGetProperty("letters", out JsonElement letters) || letters.ValueKind != JsonValueKind.Array) return null;
            return letters.EnumerateArray().Select(turn => (turn.GetProperty("cap").GetInt32(), ItemOf(turn.GetProperty("letter").GetProperty("request").GetString()!))).ToArray();
        }
        catch (Exception wrong) when (HostAnswer.Unreadable(wrong)) { return null; }
    }

    // LX9B1|M|set|order|item, as TwistDial.WriteLetter writes it.
    private static int ItemOf(string request)
    {
        string[] parts = request.TrimEnd('\n').Split('|');
        return parts is ["LX9B1", "M", PinnedMenu.Identity, PinnedMenu.Pin, var item] && int.TryParse(item, NumberStyles.None, CultureInfo.InvariantCulture, out int at)
            ? at : throw new FormatException("the turn is not of the menu");
    }
}

// The Jumble room in one hand: the dial, the three gauges, the line of N, the rows side by side and the facts of the named cap, and the
// order in which a frame feeds them. All of them stand on one head, so no two of them show two states. Nothing is asked for a part that is
// not on the screen.
public sealed class JumbleTable
{
    public const string NoRow = "There is no row of steps in this window.";
    // The line of N has no part of its own: it is a lane of the time line.
    public const string LinePart = Parts.Timeline;

    // The 45 static ν coordinates of menu I_a (b0..b34, 8 frame bits, 2 C5 dials), used by NuBand.Of at N = 0 (P8.6).
    public static readonly NuConstants NuConstants = new(
        Enumerable.Range(0, OrbitAtlas.Count).Select(o => "b" + o.ToString(CultureInfo.InvariantCulture))
            .Concat(new[] { "f0", "f3", "f6", "f8", "f11", "f22", "f25", "f32", "C5_17", "C5_28" }).ToArray(),
        Enumerable.Repeat(2, 43).Concat(new[] { 5, 5 }).ToArray(),
        new[] { 0, 3, 6, 8, 11, 22, 25, 32 },
        new[] { 17, 28 },
        new HashSet<string>(new[] { "b0", "b1", "b2", "b3", "b5", "b6", "f0", "f3", "f6" }, StringComparer.Ordinal));

    private sealed class NoSteps : IStepsHost
    {
        public StepsRow Row => StepsRow.Empty;
        public event Action? Changed { add { } remove { } }
        public string? Put(RowStep turn, UserEvent asked) => NoRow;
        public string? Lead(RowStep turn, UserEvent asked) => NoRow;
        public string? Add(RowStep macro, UserEvent asked) => NoRow;
    }

    private readonly HashSet<string> shown = new(StringComparer.Ordinal);
    private IStepsHost steps = new NoSteps();
    private string opening = "";
    private (ulong? Id, JumbleHead? At) preview;
    private IReadOnlyList<(int Cap, int Item)>? word;
    private bool measure = true, fact = true, piecesAsked, latticeFlag;
    private (LiveJumble? Live, JumbleHead? At, int? Named, bool Counted, string? Why) measured;
    private (JumbleHead? At, int? Named, CapClass Of) classed;
    // Straddler pieces cached per (At, Named) from CapFactsModel without modifying CapFacts.cs.
    private (JumbleHead? At, int? Named, IReadOnlyList<int>? Pieces) crossing;
    private JumbleHead? nuAsked;

    public TwistDial Dial { get; }
    public JumbleTrend Line { get; } = new();
    public RepairCompare Compare { get; } = new();
    /// <summary>The facts of the named cap: the one record of the window, which the card and the heads read too (W5).</summary>
    public CapFactsModel Facts { get; }
    public JumbleGauges Gauges { get; } = new();
    // Live 45-coordinate ν row at N = 0 (exact LatticeFlag) when the orbit rail is shown; null otherwise.
    public IReadOnlyList<int>? NuRow { get; private set; }
    // The gauges may show other numbers now.
    public event Action? Measured;
    // The row has other steps, or is another one: what the dial says of its checks depends on it.
    public event Action? RowChanged;
    // The live ν row for the rail's band changed.
    public event Action? NuChanged;

    public JumbleTable(SeatKeys? keys, CapFactsModel? facts = null)
    {
        Facts = facts ?? new();
        Dial = new TwistDial(keys);
        Line.Changed += () => measure = true; Compare.Changed += () => measure = true; Facts.Changed += () => { SyncCrossing(); fact = true; };
    }

    // The row of steps that takes the turns, or null while the window has none. The dial then says so, and lays nothing anywhere else.
    public IStepsHost? Steps
    {
        get => steps is NoSteps ? null : steps;
        set
        {
            IStepsHost next = value ?? new NoSteps();
            if (ReferenceEquals(next, steps)) return;
            steps.Changed -= Told; steps = next; steps.Changed += Told; Told();
        }
    }
    private void Told() => Safe.Raise(RowChanged);
    public StepsRow Row => steps.Row;

    // Why there is no state to speak of, or null: Jumble is off, or the first answer about it is not there.
    public string? Why { get; private set; } = LiveJumble.Off;

    public void Shown(string part, bool on) { if (on ? shown.Add(part) : shown.Remove(part)) measure |= on && part == Parts.Gauges; }
    private bool On(string part) => shown.Contains(part);

    // First in a frame (P8.2): Stand of CapFactsModel, JumbleTrend, RepairCompare, TwistDial, then JumbleGauges.Read.
    // `solveOpening` or `live.Opening` distinguishes solves that share the same revision number.
    public void Stand(bool jumbled, string digest, ulong revision, LiveJumble live, int? named, ulong? locks, string? solveOpening = null, bool latticeFlag = false)
    {
        string nextOpening = !string.IsNullOrEmpty(solveOpening) ? solveOpening : live.Opening;
        if (nextOpening.Length > 0) opening = nextOpening;
        JumbleHead? at = jumbled && digest.Length > 0 && opening.Length > 0 ? new(opening, revision, digest) : null;
        Why = at != null ? null : jumbled ? LiveJumble.NotYet : LiveJumble.Off;
        this.latticeFlag = at != null && latticeFlag;
        Facts.Stand(at, named);
        Line.Stand(at);
        Compare.Stand(at);
        Dial.Stand(named, at, locks);
        SyncCrossing();
        if (at == null || !this.latticeFlag || nuAsked != at)
        {
            nuAsked = null;
            if (NuRow != null) { NuRow = null; Safe.Raise(NuChanged); }
        }
        Gauges.Read(at, live, named, Line, Compare, Why ?? LiveJumble.Off);
    }

    // Then the one preview that stands, by its number, or null. Its result is read once for each state; one that the host does not give
    // now is asked for again.
    public void Preview(ulong? id, Func<ulong, string?> result)
    {
        if (preview != (id, Compare.At)) { preview = (null, null); word = null; }
        if (preview.At == null && Compare.At is { } at && id is ulong of && result(of) is { } answer) { preview = (id, at); word = PreviewTurns.Read(answer, of, at.Digest); }
        Compare.Show(word, Dial.Cap);
    }

    // Last the questions. The window's own count at the named cap goes before the facts of that cap.
    public void Follow(Func<string, string?> observe, LiveJumble live)
    {
        JumbleHead? at = Compare.At; int? named = Dial.Cap;
        CapMapModel? caps = at != null && (live.Digest, live.Revision) == (at.Digest, at.Revision) ? live.Facts?.Caps : null;
        bool gauges = On(Parts.Gauges), repairs = On(Parts.Repairs);
        if (at != null)
        {
            if (gauges || repairs) Compare.Follow(observe, repairs);
            if (gauges || On(LinePart)) Line.Follow(observe);
            bool straddlersBusy = caps != null && named is int counting && caps.Class(counting) == CapClass.Blocked && !caps.Counted(counting);
            bool wantFacts = repairs || (On(Parts.Dial) && piecesAsked && Facts.Open == CapFactKind.Straddlers);
            if (wantFacts) Facts.Follow(observe, straddlersBusy);
            SyncCrossing();
            // Live ν band at N = 0 when the rail is shown and Worker 1 is free (P8.6).
            if (On(Parts.Rail) && latticeFlag && !straddlersBusy && nuAsked != at && !(wantFacts && Facts.Page is { State: CapFactState.Waiting }))
                ReadNu(observe, at);
        }
        if (at != null && named is int cap && On(Parts.Dial) && (fact || classed != (at, named, caps?.Class(cap) ?? CapClass.Pending)))
        {
            (fact, classed) = (false, (at, named, caps?.Class(cap) ?? CapClass.Pending));
            Dial.Read(cap, at, classed.Of, crossing.At == at && crossing.Named == cap ? crossing.Pieces : null);
            Dial.Read(Facts);
        }
        var now = (live, at, named, named is int of && caps?.Counted(of) == true, Why);
        if (!gauges || !measure && ReferenceEquals(measured.Live, live) && (measured.At, measured.Named, measured.Counted, measured.Why) == (at, named, now.Item4, Why)) return;
        (measure, measured) = (false, now);
        Gauges.Read(at, live, named, Line, Compare, Why ?? LiveJumble.Off);
        Safe.Raise(Measured);
    }

    private void SyncCrossing()
    {
        if (crossing.At != Facts.At || crossing.Named != Facts.Named)
        {
            crossing = (Facts.At, Facts.Named, null);
            piecesAsked = false;
        }
        if (Facts.At != null && Facts.Named != null && Facts.Page is { Kind: CapFactKind.Straddlers, State: CapFactState.Here } page)
            crossing = (Facts.At, Facts.Named, page.Straddlers.Select(one => one.Piece).ToArray());
    }

    private void ReadNu(Func<string, string?> observe, JumbleHead at)
    {
        HostAnswer answer = HostAnswer.Ask(observe, "{\"kind\":\"nu\"}", "nu", at, null);
        if (answer.Says is HostSays.Wait or HostSays.Off || answer is { Says: HostSays.Give, Whole: false }) return;
        nuAsked = at;
        IReadOnlyList<int>? next = answer.Says == HostSays.Give ? ParseNuRow(answer.Result) : null;
        if (NuRow == null && next == null) return;
        NuRow = next;
        Safe.Raise(NuChanged);
    }

    private static IReadOnlyList<int>? ParseNuRow(JsonElement result)
    {
        try
        {
            JsonElement nu = result.GetProperty("nu");
            if (!nu.GetProperty("defined").GetBoolean()) return null;
            if (nu.TryGetProperty("values", out JsonElement values) && values.ValueKind == JsonValueKind.Array && values.GetArrayLength() == NuConstants.Count)
                return values.EnumerateArray().Select(v => v.GetInt32()).ToArray();
            if (!nu.TryGetProperty("nonzero", out JsonElement nonzero) || nonzero.ValueKind != JsonValueKind.Array) return null;
            int[] row = new int[NuConstants.Count];
            foreach (JsonElement pair in nonzero.EnumerateArray())
            {
                int index = NuConstants.Index(pair[0].GetString()!);
                if (index >= 0) row[index] = pair[1].GetInt32();
            }
            return row;
        }
        catch (Exception wrong) when (HostAnswer.Unreadable(wrong)) { return null; }
    }

    // A press on the head of a fact. One section of the part is open at a time: `section` is the list that is open, and `close` shuts it. The
    // same press again closes the fact.
    public void Fact(CapFactKind kind, string? section, Action<string> close, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        bool seen = Facts.Open == kind && section == null;
        if (section != null) close(section);
        if (seen || Facts.Open != kind) Facts.Press(kind, asked);
    }

    // "Look" on a blocked place: the pieces across the cut are open from then on.
    public void Pieces(string? section, Action<string> close, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        piecesAsked = true;
        if (Facts.Open != CapFactKind.Straddlers || section != null) Fact(CapFactKind.Straddlers, section, close, asked);
    }

    // Another solve, or none.
    public void Forget()
    {
        (opening, preview, word, measure, fact, piecesAsked, latticeFlag) = ("", (null, null), null, true, true, false, false);
        crossing = (null, null, null);
        nuAsked = null;
        if (NuRow != null) { NuRow = null; Safe.Raise(NuChanged); }
        Stand(false, "", 0, LiveJumble.Unknown, null, null);
    }

    // The ways to take a turn on the dial. Null when the row took it, else the sentence that says why not.
    public string? Take(UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        return Why is { } why ? why + "." : Dial.Take(asked, steps);
    }
    public string? Press(int place, UserEvent asked) { Dial.Choose(place, asked); return Take(asked); }
    public string? Key(string? held, string key, UserEvent asked) => Dial.ItemOf(held, key) is int item ? Press(Dial.PlaceOf(item), asked) : null;
}
