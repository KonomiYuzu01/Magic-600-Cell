using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

internal sealed class ShellCards
{
    private const string Waiting = "waits for its row";
    private readonly ChromeFrame _frame;
    private readonly JumbleHost _host;
    private readonly string _unit;
    // ADR-D03 B11 (ADR-D03.34): at most 4 cards by default; the panel's head sets the cap from 1 to 8 and removes all.
    private readonly PinnedCards _cards = new(PinnedCards.SolveCap);
    private readonly PinnedCardsPanel _panel;
    private readonly Dictionary<int, ShellPick.Picked> _locations = new();
    private ShellPick.Picked? _selection, _hover;
    private Reader _current;
    private long _revision;

    public ShellCards(ChromeFrame frame, JumbleHost host, string unit)
    {
        _frame = frame; _host = host; _unit = unit;
        _current = ReadState();
        _panel = new PinnedCardsPanel(_cards, () => _current, () => frame.Tokens) { CapControls = true };
        frame.AddDockPanel(DockSide.Right, PinnedCardsPanel.PanelId, "Cards", "palette.pin", _panel);
        frame.Rebuilt += _panel.Refresh;
        frame.Recoloured += _panel.Refresh;
        ShellPick.Changed += ObservePicks;
        ShellPick.PlacesChanged += _panel.Refresh;
        // The host and ShellTint have already subscribed, so the map, style and pose ids are ready here.
        ShellJumble.BindingChanged += Bind;
        ShellJumble.Feed.Changed += FollowMode;
        frame.TreeExiting += () =>
        {
            ShellPick.Changed -= ObservePicks;
            ShellPick.PlacesChanged -= _panel.Refresh;
            ShellJumble.BindingChanged -= Bind;
            ShellJumble.Feed.Changed -= FollowMode;
            if (_shown == this) _shown = null;
        };
        _shown = this;
        ObservePicks();
    }

    private static ShellCards? _shown;

    /// <summary>K2: the pieces that the cards and the pages follow.</summary>
    internal static IEnumerable<int> Followed => (_shown?._cards.Cards.Where(c => c.Kind == PinnedCardKind.TrackedPiece).Select(c => c.Subject) ?? []).Concat(ShellAdapters.Piece.Followed);

    /// <summary>W5.1: whether a pinned cap card for <paramref name="cap"/> is open and visible.</summary>
    internal static bool HasOpenCardFor(int cap) =>
        _shown is { _panel: { } panel } && GodotObject.IsInstanceValid(panel) && panel.IsVisibleInTree()
        && _shown._cards.Cards.Any(c => c.Kind == PinnedCardKind.Card && c.Subject == cap);

    /// <summary>W5.1: refreshes cap cards in a live solve when covers arrive or clear.</summary>
    internal static void RefreshLive()
    {
        if (_shown is { } cards && ShellJumble.Solving) cards.Bind();
    }

    /// <summary>P5: the cards for the part that shows them from now on (<see cref="PiecePageView.Caps"/>). Out of their dock before that
    /// part takes its place, since the dock frees what it held.</summary>
    internal static PinnedCardsPanel? Hand => _shown is { _panel: { } panel } && GodotObject.IsInstanceValid(panel) ? panel : null;

    internal static bool HasReference => _shown?._cards.Reference != null;
    /// <summary>The stored state of the cards: this moment's under a name, or (false) none.</summary>
    internal static void Refer(string? name, bool on = true)
    {
        if (_shown is not { } cards) return;
        if (!on) cards._cards.ClearReference();
        else if (cards.Unavailable("card.reference.set", name) is null) cards.Store(name);
    }

    private void Store(string? name)
    {
        ObservePicks();
        _cards.SetReference(_current.Freeze(string.IsNullOrWhiteSpace(name) ? _current.Name : name.Trim()));
    }

    /// <summary>K2 P2: another solve is open. The pinned cards, the reference state and the places of the picked pieces were
    /// the earlier one's; the cap on the cards is the solver's setting and stays.</summary>
    public static void Clear()
    {
        if (_shown is not { } cards) return;
        cards._locations.Clear();
        (cards._selection, cards._hover) = (null, null);
        cards._cards.ClearReference();
        cards._cards.UnpinAll();
        cards._panel.Refresh();
    }

    public static bool Handles(string command) => command is
        "card.pin" or "card.unpin" or "card.track" or "card.reference.set" or "card.reference.clear";

    // A typed cell name names a cap (C1 to C600); a piece is numbered 0 to 177,119. Without one, the selection names it.
    private int? PickedCap(string? argument) => string.IsNullOrWhiteSpace(argument) ? Picked : CapNaming.Typed(argument);
    // K2: in a live solve that is the cell where the selected piece is now. While nothing says it, or off the lattice, there is none, and
    // no cap that was named before stands in for it.
    private int? Picked => !ShellJumble.Solving ? ShellPick.Selection?.Cell ?? _host.Naming.Named
        : ShellPick.Selection == null ? _host.Naming.Named : ShellPick.NowAt((ulong)ShellJumble.Feed.State.Revision)?.Cell;
    private int? PickedPiece(string? argument) => Typed(argument, ShellStyle.PieceCount)
        ?? (ShellPick.Selection is { } pick ? (int)pick.Piece : null);

    private static int? Typed(string? argument, int count) =>
        int.TryParse(argument?.Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out var n) ? (n < count ? n : -1) : null;

    private PinnedCard? ToUnpin(string? argument) => string.IsNullOrWhiteSpace(argument) ? _cards.Cards.LastOrDefault()
        : _cards.Cards.FirstOrDefault(c => c.Id == argument.Trim());

    public string? Unavailable(string command, string? argument) => command switch
    {
        // K2 P7: a cap's facts are a jumbled state's.
        "card.pin" or "card.reference.set" when ShellJumble.Solving && !ShellJumble.Feed.State.Mode => "Jumble is off",
        "card.reference.set" when ShellJumble.Solving => ShellJumble.Live.Why is { } why ? "a reference needs this state's facts: " + why : null,
        "card.pin" => _cards.CapReason(argument, Picked),
        "card.track" => _cards.PinReason(PinnedCardKind.TrackedPiece, PickedPiece(argument)),
        "card.unpin" when ToUnpin(argument) == null => string.IsNullOrWhiteSpace(argument) ? "no pinned cards" : "no pinned card with that id",
        "card.reference.set" when ShellJumble.Bound == null => "no state is bound",
        "card.reference.clear" when _cards.Reference == null => "no reference state is set",
        _ => null,
    };

    public void Execute(string command, string? argument)
    {
        switch (command)
        {
            case "card.pin": _cards.Pin(PickedCap(argument)); break;
            case "card.track": _cards.Track(PickedPiece(argument)); break;
            case "card.unpin": _cards.Unpin(ToUnpin(argument)!.Id); break;
            case "card.reference.set": Store(argument); break;
            case "card.reference.clear": _cards.ClearReference(); break;
        }
        _frame.ShowPart(Parts.Piece);
    }

    // A pick stays with its piece when the pointer leaves. The driver also checks the selection each frame,
    // since ShellPick changes its record on another click on the same piece without raising Changed.
    public void ObservePicks()
    {
        bool refresh = Remember(ShellPick.Hover, ref _hover);
        refresh |= Remember(ShellPick.Selection, ref _selection);
        // K2: a followed piece's place holds for the revision it was picked at, and in a solve no sample's binding says that another came.
        long revision = ShellJumble.Feed.State.Revision;
        refresh |= ShellJumble.Solving && revision != _revision && _cards.Cards.Any(c => c.Kind == PinnedCardKind.TrackedPiece);
        _revision = revision;
        if (refresh) _panel.Refresh();
    }

    private bool Remember(ShellPick.Picked? pick, ref ShellPick.Picked? before)
    {
        if (ReferenceEquals(pick, before)) return false;
        before = pick;
        if (pick == null) return false;
        int piece = (int)pick.Piece;
        if (_locations.TryGetValue(piece, out var latest) && (latest.Revision > pick.Revision || latest == pick)) return false;
        _locations[piece] = pick;
        return _cards.Cards.Any(c => c.Kind == PinnedCardKind.TrackedPiece && c.Subject == piece);
    }

    private void FollowMode(JumbleState _) => Bind();

    private void Bind() => ShellJumble.Timed("cards", () =>
    {
        _current = ReadState();
        _panel.Refresh();
    });

    private Reader ReadState()
    {
        CapMapModel map = _host.CapMap.Map.Map;
        var caps = new Dictionary<int, IReadOnlyList<CardField>>();
        IReadOnlyList<CardField> Cap(int key) => caps.TryGetValue(key, out var fields) ? fields : caps[key] = ReadCap(map, key);
        return new Reader(ShellJumble.Bound ?? "Current", Cap, _host.Style, _host.PoseOf, _locations, () => (ulong)ShellJumble.Feed.State.Revision,
            () => ShellJumble.Feed.State.Mode, ShellPick.Places.Of, ShellPick.Places.Refused);
    }

    private IReadOnlyList<CardField> ReadCap(CapMapModel map, int cap)
    {
        string? record = ShellJumble.Record(cap);
        CapReadout readout = record == null ? map.Readout(cap) : CapReadout.Read(record);
        var fields = readout.Slots(_unit).Select(slot => new CardField(slot.Label, slot.Value.Kind switch
        {
            NumeralKind.Pending => ShellJumble.Solving ? LiveJumble.NoNumbers(ShellJumble.Feed.State.Mode, LiveJumble.NotYet)! : Waiting,
            NumeralKind.Value when slot.Unit is { } unit => slot.Shown + " " + unit,
            _ => slot.Shown,
        }, slot.Value.Kind != NumeralKind.Pending)).ToList();
        // W5.1, W5.2: live cap card covers from CapFactsModel (asked only when card is open and cap is named).
        if (ShellJumble.Solving)
        {
            fields.AddRange(ShellAdapters.CapFacts.CardCovers(cap));
            return fields;
        }
        CapCovers? covers = record == null ? null : CapCovers.FromRecord(record);
        fields.Add(new CardField("covered by", CapIds(covers?.CoveredBy)));
        fields.Add(new CardField("covers", CapIds(covers?.CoversCaps)));
        fields.Add(new CardField("undefined covers", CapIds(covers?.Undefined)));
        return fields;
    }

    private static string CapIds(IReadOnlyList<int>? caps) => caps == null ? Waiting : caps.Count == 0 ? "none"
        : string.Join(" ", caps.Select(CapNaming.Cell));

    private sealed class Reader(string name, Func<int, IReadOnlyList<CardField>> cap, PoseStyle? style,
        IReadOnlyList<int>? poses, IReadOnlyDictionary<int, ShellPick.Picked> locations, Func<ulong> revision, Func<bool> jumbled,
        Func<int, PiecePlace?> placed, Func<int, bool> refused) : ICardReader
    {
        public string Name => name;

        // Read every cap into the saved state, including caps the solver may pin later. The pose style's rows and
        // pick records are immutable, and the pose ids and locations get their own copies.
        public Reader Freeze(string savedName)
        {
            var savedCaps = Enumerable.Range(0, CapLayout.Caps).Select(cap).ToArray();
            ulong savedAt = revision();
            bool saved = jumbled();
            // The places of now go with the next turn, so the saved state keeps those that it had. A piece that had none then gets none.
            var places = ShellPick.Places.Known;
            return new Reader(savedName, key => savedCaps[key], style, poses?.ToArray(), new Dictionary<int, ShellPick.Picked>(locations), () => savedAt, () => saved,
                places.GetValueOrDefault, _ => true);
        }

        public IReadOnlyList<CardField> Read(PinnedCard card)
        {
            int piece = card.Subject;
            if (card.Kind == PinnedCardKind.Card) return cap(piece);
            locations.TryGetValue(piece, out var pick);
            int? row = style != null && poses != null && piece < poses.Count ? poses[piece] : null;
            // K2: in a live solve the host says where the piece is; a place that was picked before the last turn is no place of now.
            if (ShellJumble.Solving)
            {
                var place = placed(piece) is { } stands && stands.Revision == revision() ? PinnedCards.Followed(stands, (int?)pick?.Sticker)
                    : pick?.Revision != revision() && !refused(piece) ? PinnedCards.Awaited(piece)
                    : PinnedCards.Followed(piece, pick?.Revision == revision(), pick?.Cell, pick?.Slot);
                return jumbled() ? place.Concat(PinnedCards.Observed(style, row)).ToArray() : place;
            }
            return new CardField[]
            {
                new("Piece", Number(piece)),
                new("Cell", pick?.Cell is int cell ? CapNaming.Cell(cell) : Waiting),
                new("Slot", pick?.Slot is uint slot ? Number(slot) : Waiting),
                new("Pick revision", pick?.Revision.ToString(CultureInfo.InvariantCulture) ?? Waiting),
                new("Domain", row is int domain ? Number(style!.RowDomain(domain)) : Waiting),
                new("Height", row is int height ? Number(style!.RowHeight(height)) : Waiting),
                new("On lattice", row is int lattice ? (style!.RowOnLattice(lattice) ? "yes" : "no") : Waiting),
            };
        }

        private static string Number(long value) => value.ToString(CultureInfo.InvariantCulture);
    }
}
