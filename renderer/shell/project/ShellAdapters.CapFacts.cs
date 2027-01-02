using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static CapFactsAdapter CapFacts { get; } = new();
}

/// <summary>K2 W5: live facts of the named cap and jumbled state (W5.1-W5.8), sharing the host's single
/// detailed-observation worker with <see cref="CapStraddlers"/>.</summary>
internal sealed class CapFactsAdapter : IShellAdapter
{
    private static readonly HashSet<string> Rows = new(StringComparer.Ordinal)
    {
        "jumble.straddlers",
        "jumble.certificate.inspect",
        "jumble.focus.straddlers",
        "jumble.covers",
        "jumble.nu",
        "jumble.corrections.mark",
        "jumble.correction.lookup",
        "jumble.corrections.check",
    };

    private readonly CapFactsModel _model = new();
    private readonly CapStraddlerFlight _flight = new();
    private AdapterSeat? _seat;
    private CapFactsView? _view;
    private JumbleHost? _host;
    private SeatKeys? _seats;
    private ulong _adopted;

    public string? Missing => null;

    internal CapFactsModel Model => _model;
    internal CapStraddlerFlight Flight => _flight;

    public CapFactsAdapter()
    {
        _model.Changed += OnModelChanged;
    }

    public IReadOnlyList<CardField> CardCovers(int cap) =>
        _model.CardCoversFields(cap, D02.ShellJumble.Feed.State.Mode);

    public bool Handles(string command, string? argument) =>
        _seat != null && D02.ShellJumble.Solving && Rows.Contains(command);

    public string? Unavailable(string command, string? argument)
    {
        if (_seat is null) return SessionRows.NoSession;
        if (!D02.ShellJumble.Feed.State.Mode) return LiveJumble.Off;
        int? named = D02.ShellJumble.Host?.Naming.Named;
        switch (command)
        {
            case "jumble.straddlers":
            case "jumble.covers":
                return named == null ? CapFactsModel.NoCap : null;
            case "jumble.certificate.inspect":
                if (named == null) return CapFactsModel.NoCap;
                if (!string.IsNullOrWhiteSpace(argument) && ParsePiece(argument) == null)
                    return "enter a piece number, 0 to " + (D02.ShellStyle.PieceCount - 1).ToString(CultureInfo.InvariantCulture);
                return null;
            case "jumble.focus.straddlers":
                if (named is not int c) return CapFactsModel.NoCap;
                return CurrentCapClass(c) == CapClass.Blocked ? null : "cap " + CapNaming.Cell(c) + " is not blocked";
            case "jumble.nu":
                return null;
            case "jumble.correction.lookup":
                return !string.IsNullOrWhiteSpace(argument) && CapFactsModel.ParseCorrectionId(argument) == null
                    ? "enter a correction id, 0 to 35 or c00 to c35"
                    : null;
            case "jumble.corrections.mark":
                if (CapFactsModel.ParseMark(argument) is not { } mark)
                    return "enter a correction id and multiplicity, as in 35 +1";
                return _model.MarkRefusal(mark.Id, mark.By);
            case "jumble.corrections.check":
                return _model.Marks.Count == 0 ? "Mark at least one correction first." : null;
            default:
                return null;
        }
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat) return;
        if (asked == null)
        {
            seat.Frame.Say("This action needs the solver's press.", true);
            return;
        }
        EnsureView();
        SyncStand();
        switch (command)
        {
            case "jumble.straddlers":
                OpenHead(CapFactKind.Straddlers, asked);
                _view?.FocusHead(CapFactKind.Straddlers);
                break;
            case "jumble.certificate.inspect":
                OpenHead(CapFactKind.Straddlers, asked);
                int? piece = ParsePiece(argument)
                    ?? (D02.ShellPick.Selection is { } sel ? (int?)sel.Piece : null)
                    ?? (_model.Page is { Kind: CapFactKind.Straddlers, Straddlers.Count: > 0 } p ? (int?)p.Straddlers[0].Piece : null);
                if (piece is int target)
                {
                    _model.InspectStraddler(target, asked);
                    ChoosePieceInBothViews(target);
                }
                _view?.FocusHead(CapFactKind.Straddlers);
                break;
            case "jumble.focus.straddlers":
                OpenHead(CapFactKind.Straddlers, asked);
                CapClass cls = _model.Named is int namedCap ? CurrentCapClass(namedCap) : CapClass.Pending;
                if (_model.CanFocusStraddlers(cls))
                    _model.SetFocusStraddlers(!_model.FocusStraddlers, cls, asked);
                else
                    seat.Frame.Say("Loading pieces across the cut first.", false);
                _view?.FocusHead(CapFactKind.Straddlers);
                break;
            case "jumble.covers":
                OpenHead(CapFactKind.Covers, asked);
                _view?.FocusHead(CapFactKind.Covers);
                break;
            case "jumble.nu":
                OpenHead(CapFactKind.Nu, asked);
                _view?.FocusHead(CapFactKind.Nu);
                break;
            case "jumble.correction.lookup":
                if (CapFactsModel.ParseCorrectionId(argument) is int lookupId)
                {
                    _model.LookupCorrection(lookupId, asked);
                    _view?.FocusHead(CapFactKind.Nu);
                }
                else
                {
                    OpenHead(CapFactKind.Nu, asked);
                    _view?.FocusLookup();
                }
                break;
            case "jumble.corrections.mark":
                if (CapFactsModel.ParseMark(argument) is { } mark)
                {
                    _model.MarkCorrection(mark.Id, mark.By, asked);
                    OpenHead(CapFactKind.Nu, asked);
                    _view?.FocusHead(CapFactKind.Nu);
                }
                break;
            case "jumble.corrections.check":
                if (_model.PressCheckCorrections(asked) is { } why)
                    seat.Frame.Say(why, true);
                else
                    _view?.FocusHead(CapFactKind.Nu);
                break;
        }
    }

    public void Attach(AdapterSeat seat)
    {
        if (!D02.ShellJumble.Solving || seat.Library is null || seat.Host == IntPtr.Zero) return;
        _seat = seat;
        seat.Feed.Received += OnReceipt;
        seat.Feed.Closed += ForgetSolve;
        D02.ShellJumble.BindingChanged += OnBindingChanged;
        LoadSeatKeys();
        EnsureView();
        SyncStand();
    }

    public void Step(ulong adopted)
    {
        if (_seat is null) return;
        _adopted = adopted;
        EnsureView();
        SyncStand();
        if (_model.At is not { } at) return;
        bool cardOpen = _model.Named is int cap && D02.ShellCards.HasOpenCardFor(cap);
        bool busy = _flight.Busy(at, _model.Named);
        _model.Follow(ShellAdapters.Observation.Detail, busy, cardOpen);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= OnReceipt;
            seat.Feed.Closed -= ForgetSolve;
        }
        D02.ShellJumble.BindingChanged -= OnBindingChanged;
        if (_host is { } host)
        {
            host.SyncLiveStraddlers(null, null);
            host.LiveStraddlers = null;
            if (GodotObject.IsInstanceValid(host.Surface)) host.Surface.SetCapFacts(null);
        }
        if (_view is { } view && GodotObject.IsInstanceValid(view))
        {
            view.QueueFree();
        }
        (_seat, _view, _host, _seats) = (null, null, null, null);
        ForgetSolve();
    }

    private void EnsureView()
    {
        if (_view != null && GodotObject.IsInstanceValid(_view)) return;
        if (_seat is not { } seat || D02.ShellJumble.Host is not { Samples: false } host || !GodotObject.IsInstanceValid(host.Surface)) return;
        _host = host;
        host.LiveStraddlers = LiveStraddlersOf;
        var view = new CapFactsView(_model, host.Inspect, () => host.CapMap.Map.Map, () => seat.Frame.Tokens, () => _seats);
        view.StraddlerChosen += (piece, asked) =>
        {
            _model.InspectStraddler(piece, asked);
            ChoosePieceInBothViews(piece);
        };
        view.ExitPieceChosen += (piece, _) => ChoosePieceInBothViews(piece);
        view.FocusStraddlersToggled += (on, asked) =>
        {
            CapClass cls = _model.Named is int c ? CurrentCapClass(c) : CapClass.Pending;
            _model.SetFocusStraddlers(on, cls, asked);
        };
        view.MorePressed += asked => _model.PressMore(asked);
        view.CheckPressed += asked =>
        {
            if (_model.PressCheckCorrections(asked) is { } why) seat.Frame.Say(why, true);
        };
        _view = view;
        host.Surface.SetCapFacts(view);
    }

    private void LoadSeatKeys()
    {
        if (_seats != null) return;
        if (ShellChrome.DesignFolder() is not { } folder) return;
        string path = Path.Combine(folder, "keymap.json");
        if (!File.Exists(path)) return;
        try { _seats = SeatKeys.Read(File.ReadAllText(path)); }
        catch { _seats = null; }
    }

    private void OpenHead(CapFactKind kind, UserEvent asked)
    {
        if (_model.Open != kind) _model.Press(kind, asked);
    }

    private void ForgetSolve()
    {
        _flight.Clear();
        _model.Forget();
        _host?.SyncLiveStraddlers(null, null);
    }

    private void OnReceipt(CommandReceipt receipt)
    {
        if (receipt.Opens)
        {
            _flight.Clear();
            SyncStand();
            return;
        }
        SyncStand();
        if (_model.FollowReceipt(receipt))
        {
            EnsureView();
            _view?.FocusHead(CapFactKind.Exit);
        }
    }

    private void OnBindingChanged()
    {
        SyncStand();
        SyncFocus();
        if (_view is { } view && GodotObject.IsInstanceValid(view)) view.Refresh();
    }

    // With the room on one table its head is the head of these facts too (JumbleTable.Stand).
    private void SyncStand()
    {
        if (D02.ShellJumble.HasTable) return;
        JumbleState state = D02.ShellJumble.Feed.State;
        string opening = D02.ShellJumble.Live.Opening is { Length: > 0 } liveOpen ? liveOpen : _seat?.Feed.Last?.Opening ?? "";
        string digest = D02.ShellJumble.StateDigest;
        JumbleHead? head = state.Mode && opening.Length > 0 && digest.Length > 0
            ? new JumbleHead(opening, (ulong)Math.Max(0, state.Revision), digest)
            : null;
        int? named = D02.ShellJumble.Host?.Naming.Named;
        _model.Stand(head, named);
    }

    private CapClass CurrentCapClass(int cap) =>
        D02.ShellJumble.Host?.CapMap.Map.Map.Class(cap) ?? CapClass.Pending;

    private IReadOnlyCollection<int>? LiveStraddlersOf(int cap) =>
        _model.Named == cap ? _model.HighlightedStraddlers(CurrentCapClass(cap)) : null;

    private void SyncFocus()
    {
        if (_host is not { } host) return;
        int? cap = _model.Named;
        IReadOnlyList<int>? pieces = cap is int c ? _model.HighlightedStraddlers(CurrentCapClass(c)) : null;
        host.SyncLiveStraddlers(cap, pieces);
    }

    private void OnModelChanged()
    {
        SyncFocus();
        D02.ShellCards.RefreshLive();
        if (_view is { } view && GodotObject.IsInstanceValid(view)) view.Refresh();
    }

    // W5.3 & W5.6: selects a piece in both views from the host's piece places for the current revision.
    private void ChoosePieceInBothViews(int piece)
    {
        if (_seat is not { Library: { } library } seat || seat.Host == IntPtr.Zero) return;
        string? answer = library.PiecePlaces(seat.Host, _adopted, [piece]) == HostLibrary.Ok ? library.Answer(seat.Host) : null;
        if (seat.Follow() || answer == null || PiecePlaces.Read(answer, _adopted, [piece])?.Places is not [var place]) return;
        int sticker = place.Stickers.Min();
        uint? slot = (uint?)place.SlotOf(sticker);
        D02.ShellPick.Choose(new D02.ShellPick.Picked((uint)piece, (uint)sticker, slot, place.Lattice, HostLibrary.Local, _adopted));
        if (place.Lattice && slot is uint s)
        {
            D02.ShellLocal.Aim();
            ShellAdapters.Find.Toward(seat, (int)(s / PlaceNames.Regions));
        }
    }

    private static int? ParsePiece(string? argument) =>
        int.TryParse(argument?.Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out int n) && n < D02.ShellStyle.PieceCount ? n : null;
}
