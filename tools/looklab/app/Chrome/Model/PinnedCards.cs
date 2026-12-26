using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

public enum PinnedCardKind { Card, TrackedPiece }
public enum InPlaceControl { FloatingBand, HoverReadouts, SwatchPopovers }

public sealed record PinnedCard(string Id, PinnedCardKind Kind, int Subject, string Title);
// `Known` is false for words that stand where a value is not known: they are neither equal to a reference nor different from it.
public sealed record CardField(string Label, string Value, bool Known = true);
public sealed record CardRow(string Label, string Current, string? Reference, bool Differs);

public interface ICardReader
{
    string Name { get; }
    IReadOnlyList<CardField> Read(PinnedCard card);
}

// ADR-D01.24: pinned subjects follow the current reader. The reference reader belongs to one saved state.
public sealed class PinnedCards
{
    public const int DefaultCap = 6;
    // ADR-D03.34 (B11; T3-Q8 (A)): the solving surface pins at most 4 by default; the cap is set from 1 to 8.
    public const int SolveCap = 4, MinCap = 1, MaxCap = 8;
    public int Cap { get; private set; }
    public IReadOnlyList<PinnedCard> Cards { get; }
    public string? Reference => reference?.Name;
    public IReadOnlyCollection<InPlaceControl> Enabled => enabled.ToArray();
    public event Action? Changed;
    private readonly List<PinnedCard> cards = new();
    private readonly HashSet<InPlaceControl> enabled = new();
    private ICardReader? reference;

    public PinnedCards(int cap = DefaultCap)
    {
        if (cap < 1) throw new ArgumentOutOfRangeException(nameof(cap));
        Cap = cap; Cards = cards.AsReadOnly();
    }

    public string? PinReason(PinnedCardKind kind, int? subject)
    {
        if (subject is not int key || key < 0)
            return kind == PinnedCardKind.TrackedPiece ? "select a piece first" : "select a cap or name one first";
        if (cards.Any(c => c.Kind == kind && c.Subject == key)) return "that subject is already pinned";
        return cards.Count >= Cap ? FormattableString.Invariant($"at most {Cap} pinned {(Cap == 1 ? "card" : "cards")}; unpin one first") : null;
    }

    // Why card.pin pins nothing, or null: with an argument the cell typed there, else the cap picked or named.
    public string? CapReason(string? argument, int? picked)
    {
        if (string.IsNullOrWhiteSpace(argument)) return PinReason(PinnedCardKind.Card, picked);
        var (cap, error) = CapNaming.Parse(argument);
        return error ?? PinReason(PinnedCardKind.Card, cap);
    }

    public string? Pin(int? subject, string? title = null) => Add(PinnedCardKind.Card, subject, title);
    public string? Track(int? piece) => Add(PinnedCardKind.TrackedPiece, piece, null);

    private string? Add(PinnedCardKind kind, int? subject, string? title)
    {
        if (PinReason(kind, subject) is { } reason) return reason;
        cards.Add(Card(kind, subject!.Value, title)); Safe.Raise(Changed);
        return null;
    }

    private static PinnedCard Card(PinnedCardKind kind, int subject, string? title)
    {
        string key = subject.ToString(CultureInfo.InvariantCulture);
        bool tracked = kind == PinnedCardKind.TrackedPiece;
        string label = tracked ? "Tracked piece " + key : "Cap " + (subject is >= 0 and < CapLayout.Caps ? CapNaming.Cell(subject) : key);
        return new PinnedCard((tracked ? "piece-" : "card-") + key, kind, subject,
            string.IsNullOrWhiteSpace(title) ? label : title);
    }

    // ADR-D03.34: the cap is set from 1 to 8; null when it is set, else why not. Lowering the cap removes no card: it
    // stops new pins until cards are unpinned.
    public string? SetCap(int cap)
    {
        if (cap < MinCap || cap > MaxCap) return FormattableString.Invariant($"the cap is {MinCap} to {MaxCap}");
        if (cap == Cap) return null;
        Cap = cap; Safe.Raise(Changed);
        return null;
    }

    // K2: the card of a piece that is followed in a live solve, at the place that the host says (PiecePlaces). `sticker` is the
    // one that was picked: its cell and slot, or those of every sticker where the piece was named by its number.
    public static IReadOnlyList<CardField> Followed(PiecePlace now, int? sticker)
    {
        int[] slots = now.Slots == null ? Array.Empty<int>() : sticker is int one && now.SlotOf(one) is int slot ? new[] { slot } : now.Slots.ToArray();
        string All(Func<int, string> name) => now.Lattice ? string.Join(" ", slots.Select(name).Distinct()) : OffLattice;
        return new CardField[]
        {
            new("Piece", now.Piece.ToString(CultureInfo.InvariantCulture)),
            new("Cell", All(at => CapNaming.Cell(PiecePlace.CellOf(at)))), new("Slot", All(at => at.ToString(CultureInfo.InvariantCulture))),
            new("Home", now.Home ? "yes" : "no"),
        };
    }

    // The same from a new picture to the host's answer, some frames: nothing is said of the place, and nothing is asked for.
    public static IReadOnlyList<CardField> Awaited(int piece) => new CardField[]
        { new("Piece", piece.ToString(CultureInfo.InvariantCulture)), new("Cell", "…"), new("Slot", "…"), new("Home", "…") };

    // The same where the host gives no answer. The place is then known from a pick only, and only at the revision that the pick was
    // made at (now): after a turn the piece may stand elsewhere, so the card asks for another pick and never repeats the old place.
    public const string PickAgain = "pick it again", OffLattice = "off the lattice";
    public static IReadOnlyList<CardField> Followed(int piece, bool now, int? cell, uint? slot) => new CardField[]
    {
        new("Piece", piece.ToString(CultureInfo.InvariantCulture)),
        new("Cell", !now ? PickAgain : cell is int at ? CapNaming.Cell(at) : OffLattice, now),
        new("Slot", !now ? PickAgain : slot is uint stands ? stands.ToString(CultureInfo.InvariantCulture) : OffLattice, now),
    };

    // K2 P7: and its domain and height in the open jumbled solve, whose pose row is `row`, or that they are not known yet.
    public static IReadOnlyList<CardField> Observed(PoseStyle? style, int? row) => new CardField[]
    {
        Of("Domain", style, row, (s, r) => s.RowDomain(r).ToString(CultureInfo.InvariantCulture)),
        Of("Height", style, row, (s, r) => s.RowHeight(r).ToString(CultureInfo.InvariantCulture)),
        Of("On lattice", style, row, (s, r) => s.RowOnLattice(r) ? "yes" : "no"),
    };
    private static CardField Of(string label, PoseStyle? style, int? row, Func<PoseStyle, int, string> read) =>
        style is { } s && row is int r ? new(label, read(s, r)) : new(label, LiveJumble.NotYet, false);

    // ADR-D03.34: one action removes all. The reference state stays. Returns how many cards went.
    public int UnpinAll()
    {
        int removed = cards.Count;
        if (removed == 0) return 0;
        cards.Clear(); Safe.Raise(Changed);
        return removed;
    }

    // The panel's count line: the cards pinned against the cap.
    public string CountWords => FormattableString.Invariant($"{cards.Count} of {Cap} pinned");

    public bool Unpin(string id)
    {
        if (cards.RemoveAll(c => c.Id == id) == 0) return false;
        Safe.Raise(Changed);
        return true;
    }

    public IReadOnlyList<CardRow> Rows(PinnedCard card, ICardReader current)
    {
        IReadOnlyList<CardField>? saved = reference?.Read(card);
        return current.Read(card).Select(field =>
        {
            CardField? was = saved?.FirstOrDefault(f => f.Label == field.Label);
            return new CardRow(field.Label, field.Value, saved == null ? null : was?.Value ?? "-", was is { Known: true } && field.Known && was.Value != field.Value);
        }).ToArray();
    }

    public void SetReference(ICardReader saved) { reference = saved; Safe.Raise(Changed); }

    public void ClearReference()
    {
        if (reference == null) return;
        reference = null; Safe.Raise(Changed);
    }

    public string? Enable(InPlaceControl control, Provenance source)
    {
        if (source != Provenance.Script) return "only a script may enable in-place controls";
        if (enabled.Add(control)) Safe.Raise(Changed);
        return null;
    }

    public void Disable(InPlaceControl control)
    {
        if (enabled.Remove(control)) Safe.Raise(Changed);
    }

    public string Store() => string.Join("\n", cards.Select(c =>
        FormattableString.Invariant($"{c.Kind}|{c.Subject}|{JsonSerializer.Serialize(c.Title)}"))
        .Prepend(FormattableString.Invariant($"cap|{Cap}")));

    // Each line stands on its own. The order of the readable subjects is kept for unpinning the newest.
    public void Restore(string text)
    {
        int? cap = null;
        var restored = new List<PinnedCard>();
        foreach (string line in text.Split('\n', StringSplitOptions.RemoveEmptyEntries))
        {
            string[] parts = line.TrimEnd('\r').Split('|', 3);
            if (parts.Length < 2 || !int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out int number)) continue;
            if (parts[0] == "cap" && parts.Length == 2 && number > 0) cap = number;
            if (parts.Length != 3 || parts[0] is not (nameof(PinnedCardKind.Card) or nameof(PinnedCardKind.TrackedPiece))) continue;
            try
            {
                if (JsonSerializer.Deserialize<string>(parts[2]) is { } title)
                    restored.Add(Card(parts[0] == nameof(PinnedCardKind.Card) ? PinnedCardKind.Card : PinnedCardKind.TrackedPiece, number, title));
            }
            catch (JsonException) { }
        }
        if (cap == null && restored.Count == 0) return;
        Cap = cap ?? Cap;
        cards.Clear(); cards.AddRange(restored.DistinctBy(c => c.Id).Take(Cap));
        Safe.Raise(Changed);
    }
}
