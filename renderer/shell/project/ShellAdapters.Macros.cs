using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P4, and the round of the ADR changes, P6: the macros of the open solve, their shelf, sockets and source, and the macro in
/// hand. The host keeps the library and the choice (HostLibrary.Readings.cs), and <see cref="MacroDesk"/> has the rules.</summary>
internal interface IMacrosAdapter : IShellAdapter
{
    /// <summary>The parts `shelf` and `source` (<see cref="ShellParts"/>), or null where this window has none.</summary>
    IPartControl? Shelf(ChromeFrame frame, CommandRegistry registry);
    IPartControl? Source(ChromeFrame frame);

    /// <summary>The macro of a record, for its tile beside its name in another panel, or null while it is not read.</summary>
    SolveMacro? Macro(string record);
    void Redraw();
    /// <summary>A tile of the shelf was let go over the steps: null, or why it was not added.</summary>
    string? Drop(string tile, UserEvent by);
    /// <summary>What a recording that still runs is called in the question before a close or another solve, or null.</summary>
    (string Name, string Of)? Recording { get; }
    /// <summary>Asks for the name of a macro from entries of the history: the args and the turns that the host gave.</summary>
    void Name(string args, long letters);
    /// <summary>Keeps the turns from one entry of the history to another as the reference word (P6.24). Why not, or null.</summary>
    string? Refer(long first, long last, UserEvent by);
    /// <summary>The macro that a certificate is asked for, or why there is none.</summary>
    (SolveMacro? Macro, string? Why) Certified();
    /// <summary>Opens the shelf's naming question filled with a literal word, or returns one sentence why it is not one.</summary>
    string? NameWord(string? text, string? emptyWhy = null);
    (IReadOnlyList<SolveMacro> Macros, string? Why) ExportTargets();
    IEnumerable<string> KnownNames();
}

internal static partial class ShellAdapters
{
    public static IMacrosAdapter Macros { get; } = new MacrosAdapter();
}

/// <summary>Brings the receipts and one reading a frame to <see cref="MacroDesk"/>. A press on the shelf, a key, the palette
/// and a tile's menu all come to <see cref="Execute"/> or to the desk, and both send by the one way to the session
/// (<see cref="SessionGate"/>).</summary>
internal sealed class MacrosAdapter : IMacrosAdapter, IMacroWindow
{
    private MacroDesk? _desk;
    private MacroWindow? _window;
    private AdapterSeat? _seat;
    private DeskChange? _change;
    // The marked places of the history, for their shelf, and what of the further shelves was put up.
    private readonly SolveOne<SolveMark[]> _marks = new(SolveRequests.Marks);
    private (SolveMark[]? Marks, LockList? Locks, ModuleList? Modules, string? Opening) _put;
    private bool _asked;
    private bool? _jumble;
    // The revision of the picture that is shown.
    private ulong _adopted;

    public string? Missing => null;

    private SolveMacros? Model => _desk?.Macros;

    public IPartControl? Shelf(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps its window as it is.
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        // The places of the model are read on a thread of their own, and until then no place is known.
        var places = new StencilPlaces(position => Places?.Orbit(position), orbit => Places?.Positions(orbit).ToArray() ?? [],
            cell => Places is { } of ? Enumerable.Range(cell * CorePlaces.StickersPerCell, CorePlaces.StickersPerCell).Select(slot => of.Position(slot)).OfType<int>().ToArray() : []);
        var desk = _desk = new MacroDesk(this, places, PlaceNames.Position, () => System.Environment.TickCount64);
        desk.Macros.Told += () => { ShellAdapters.History.Redraw(); ShellAdapters.Draft.Redraw(); ShellAdapters.Steps.Redraw(); };
        _change = new DeskChange(row => registry.Commands.TryGetValue(row, out var command) ? command.Label : null);
        _window = new MacroWindow(this, desk, () => frame.Tokens);
        return _window.Shelf;
    }

    public IPartControl? Source(ChromeFrame frame) => _window?.Source;

    private static StripPlaces? Places => ShellAdapters.Strip.Places();

    public SolveMacro? Macro(string record) => Model?.Macro(record);
    public (IReadOnlyList<SolveMacro> Macros, string? Why) ExportTargets() => Model?.ExportTargets() ?? (Array.Empty<SolveMacro>(), SessionRows.NoSession);
    public string? Refer(long first, long last, UserEvent by) => _desk is { } desk ? desk.Refer(first, last, by) : SessionRows.NoSession;
    public (SolveMacro? Macro, string? Why) Certified() => _desk?.Shelf.At?.Macro is not { } macro ? (null, _desk?.Present == null ? SessionRows.NoSession : SolveMacroWords.NoneChosen) : macro.Refusal?.Why is { } why ? (null, why) : (macro, null);
    public IEnumerable<string> KnownNames() => Model?.List.Shown?.Macros.Select(m => m.Name) ?? Array.Empty<string>();

    /// <summary>The rail has another order, which the rows of the shelf follow.</summary>
    public void Redraw()
    {
        if (_window is not { } window || ShellAdapters.Rail.Order is not { } order) return;
        window.Shelf.Tiles.Order = order;
        window.Desk.Shelf.Order(order);
    }

    public void Name(string args, long letters)
    {
        if (_seat is not { } seat || _window is not { } window) return;
        ShellAdapters.Reveal(seat, SolveMacros.OpenRow, () => _window?.Shelf, Open, () =>
        {
            window.Desk.Macros.Name(args, letters);
            window.Shelf.Take();
        });
    }

    public string? NameWord(string? text, string? emptyWhy = null)
    {
        if (text == null) return emptyWhy ?? SolveMacros.BadWord;
        if (_seat is not { } seat || _window is not { } window || Model?.Present == null) return SessionRows.NoSession;
        var (_, _, _, why) = SolveMacros.ParseWord(text);
        if (why != null) return why;
        ShellAdapters.Reveal(seat, SolveMacros.OpenRow, () => _window?.Shelf, Open, () =>
        {
            if (window.Desk.Macros.NameWord(text) is { } late) seat.Frame.Say($"Save as a macro: {RowWords.Plain(late)}", true);
            else window.Shelf.Take();
        });
        return null;
    }

    private static void Open(ChromeFrame frame) => frame.ShowPart(Parts.Shelf);

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _window is not { } window)
        {
            return;
        }
        _seat = seat;
        seat.Frame.OnViews.AddChild(window.Hand);
        seat.Feed.Received += Take;
        seat.Feed.Closed += Closed;
        seat.Frame.OnLook(window.Dress);
        Redraw();
        if (seat.Feed.Last is { } last)
        {
            Take(last);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat && _window is { } window)
        {
            seat.Feed.Received -= Take;
            seat.Feed.Closed -= Closed;
            seat.Frame.OffLook(window.Dress);
            if (GodotObject.IsInstanceValid(window.Hand)) window.Hand.QueueFree();
        }
        // The host ends: no call of it from here on.
        _seat = null;
        _desk?.Close();
        Forget();
        (_desk, _window, _change) = (null, null, null);
    }

    private void Take(CommandReceipt receipt)
    {
        var was = _desk?.Present;
        _desk?.Take(receipt);
        if (receipt.Moment?.Opening != was?.Opening) Forget();
        if (receipt.Moment?.Workspace != was?.Workspace || receipt.Moment?.Opening != was?.Opening) { _change?.Due(); _marks.Due(); }
    }

    private void Closed()
    {
        _desk?.Close();
        Forget();
    }

    /// <summary>Another solve is open, or none: nothing that was read or typed for the earlier one stays.</summary>
    private void Forget()
    {
        _change?.Forget();
        _marks.Forget();
        (_put, _asked, _jumble) = (default, false, null);
        _window?.Forget();
    }

    public (string Name, string Of)? Recording => Model?.Unstopped(this);

    public bool Handles(string command, string? argument) =>
        _desk != null && (SolveMacros.Handles(command, argument) || argument == null && ShelfView.Shows(command) || (command == SolveCrossing.OnRow && Model!.Recordings.Capturing != null));

    public string? Unavailable(string command, string? argument) => _seat is null || Model is not { } macros ? SessionRows.NoSession
        : command == SolveCrossing.OnRow && macros.Recordings.Capturing != null ? ShellAdapters.Crossing.Unavailable(command, argument)
        : Page(command, argument) ? macros.Present == null ? SessionRows.NoSession : null
        : macros.Why(command, argument);
    private static bool Page(string command, string? argument) => argument == null && ShelfView.Shows(command) && !SolveMacros.Handles(command, argument);

    /// <summary>At most one reading, after the frame is submitted, and none while the parts are out of sight, a turn moves or a
    /// key is on its way or waits for its turn.</summary>
    public void Step(ulong adopted)
    {
        if (_adopted != adopted) { _adopted = adopted; _desk?.Last.Seen(); }
        if (_seat is not { } seat || _window is not { } window || !GodotObject.IsInstanceValid(window.Shelf)) return;
        var waits = D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;
        window.Step(waits);
        foreach (var part in new IPartControl[] { window.Shelf, window.Source })
            if (part.Filled && seat.Frame.Needs is { } needs && needs.Waits(part.Id)) needs.Reach(part.Id);
        if (!window.Shelf.Seen) return;
        if (!waits && window.Desk.Present is { } present)
        {
            if (_change is { } change && change.Step(this, present)) window.Shelf.Again();
            else if (_marks.Wants) _marks.Step(this, present);
        }
        Further(window.Desk);
    }

    // ----- the further shelves -----

    // What stands there is what the parts know that have it: the groups that a layer holds, the marked places of the history and the modules.
    private void Further(MacroDesk desk)
    {
        // The constructions of the last buffer are of 600-cell-Full alone, in the order in which the engine names them.
        if (_jumble != (desk.Present?.Mode != SolveCrossing.JumbleOff))
        {
            _jumble = desk.Present?.Mode != SolveCrossing.JumbleOff;
            desk.Shelf.Put(ShelfKind.LastBuffer, _jumble == true ? [] : LastBuffer.Families.Select(one => new ShelfThing(one.Id, one.Name, one.Does)).ToArray());
        }
        if (!_asked && desk.Present != null) { _asked = true; ShellAdapters.Modules.Look(); }
        var now = (_marks.Shown, ShellAdapters.Piece.Locked, ShellAdapters.Modules.List, desk.Present?.Opening);
        if (now == _put) return;
        _put = now;
        var groups = now.Locked?.Layers.SelectMany(layer => layer.Groups.Select(group => (group, layer))).GroupBy(one => one.group.Name).ToArray() ?? [];
        ShelfThing Group(IGrouping<string, (LockGroup Group, LockLayer Layer)> one) =>
            new(one.First().Layer.Name, PieceRequests.Bare(one.Key), $"{SolveHistory.Counted(one.First().Group.Members, "member")}, held by {string.Join(", ", one.Select(held => held.Layer.Name))}");
        bool Block(IGrouping<string, (LockGroup Group, LockLayer Layer)> one) => one.First().Group.Kind == "block" || one.Key.StartsWith("block/", StringComparison.Ordinal);
        desk.Shelf.Put(ShelfKind.Blocks, groups.Where(Block).Select(Group).ToArray());
        desk.Shelf.Put(ShelfKind.Sets, groups.Where(one => !Block(one)).Select(Group).ToArray());
        desk.Shelf.Put(ShelfKind.States, now.Shown?.Select(mark => new ShelfThing(mark.Entry.ToString(System.Globalization.CultureInfo.InvariantCulture), mark.Name, SolveHistory.Counted(mark.Turns, "turn"))).ToArray() ?? [], _marks.Untold?.Why);
        ShelfThing Tool(ModuleLine line) => new(line.Name, line.Name, line.Stands + (line.Why is { } why ? "\n" + RowWords.Plain(why) : ""));
        desk.Shelf.Put(ShelfKind.Tools, now.List?.Lines.Where(line => !line.Under).Select(Tool).ToArray() ?? []);
        desk.Shelf.Put(ShelfKind.OwnTools, now.List?.Lines.Where(line => line.Under).Select(Tool).ToArray() ?? []);
    }

    // ----- what the desk and its parts ask of the window -----

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes
    /// over to it before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat)
        {
            return request.Failed(SessionRows.NoSession);
        }
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }

    public string? Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    /// <summary>A row of the desk goes the way of every row, as the act of the press that it is for.</summary>
    public SentCall Send(string row, string args, UserEvent by)
    {
        if (_seat is not { } seat) return new SentCall(SentState.NotSent, Why: SessionRows.NoSession);
        var sent = seat.Send(row, args, by);
        seat.Follow();
        return sent;
    }

    public string? Result(string command, string request, string digest) => _seat is { Library: { } library } seat && library.JobResult(seat.Host, command, request, digest) == HostLibrary.Ok ? library.Answer(seat.Host) : null;

    /// <summary>The labels of the picture that is shown, which a moment later is of the newest state; the desk asks again then.</summary>
    public bool? Home(int piece)
    {
        if (_seat is not { Library: { } library } seat) return null;
        var answer = library.PiecePlaces(seat.Host, _adopted, [piece]) == HostLibrary.Ok ? library.Answer(seat.Host) : null;
        return seat.Follow() || answer is null || PiecePlaces.Read(answer, _adopted, [piece])?.Places is not [var place] ? null : place.Home;
    }

    public bool Loose => ShellAdapters.Steps.Model?.HasLoose == true;
    public int? Chosen => ShellAdapters.Rail is { Listed: true, Chosen: { } listed } ? listed.Position
        : ShellAdapters.Piece.Picked is { Slot: { } slot } ? Places?.Position(slot) : null;
    public (ulong Preview, int Turn)? Slider => D02.ShellPreview.Pair is { Now.Host: { Id: { } id } } pair ? (id, pair.At) : null;

    /// <summary>The views with what is drawn of each place. Seen is pure, and the tables and the views that are handed out change no more,
    /// so the places are worked out on a thread of their own (<see cref="StencilLayer"/>).</summary>
    public (long Seen, IReadOnlyList<StencilPane> Panes)? Views
    {
        get
        {
            if (_seat is not { } seat || Places is not { } places) return null;
            var (seen, _, whole) = seat.Panes(places.Core);
            return (seen, whole.Select(pane => new StencilPane(pane.Name, pane.Rect, orbits => Drawn(places, pane, orbits))).ToArray());
        }
    }

    private static IEnumerable<StencilPoint> Drawn(StripPlaces places, D02.ShellGrip.GripPane pane, IReadOnlySet<int>? orbits)
    {
        for (int slot = 0; slot < places.Firsts.Length; slot++)
        {
            if (places.Position(slot) is not { } position || orbits != null && !(places.Orbit(position) is { } orbit && orbits.Contains(orbit))) continue;
            if (places.Core.Seen(slot, pane.View) is { Placed: true } at) yield return new StencilPoint(position, pane.Rect.Position.X + at.X * pane.Rect.Size.X, pane.Rect.Position.Y + at.Y * pane.Rect.Size.Y, at.Depth);
        }
    }

    public string? ViewAt(Vector2 at)
    {
        if (_seat is not { } seat || Covered || seat.Frame.OwnerAt(at) is not { Over: null, View: { } view } || Places is not { } places) return null;
        string name = ReferenceEquals(view, seat.Frame.Global) ? ViewChoice.Global : ViewChoice.Local;
        return seat.Panes(places.Core).Whole.Where(pane => pane.Rect.HasPoint(at) && (pane.Name == ViewChoice.Global) == (name == ViewChoice.Global)).Select(pane => pane.Name).FirstOrDefault();
    }

    public string? KeysView => _seat?.Frame.Choice.Chosen ?? _seat?.Frame.Choice.Last;
    public bool Covered => _seat?.Frame.OpenOverlay != null;
    public void Say(string why) => _seat?.Frame.Say(RowWords.Plain(why) ?? why, true);

    public string? Why(string row, string? argument) => _seat is not { } seat ? SessionRows.NoSession : seat.Registry.Commands.ContainsKey(row) ? seat.Why(row, argument) : RowWords.NotBuilt;
    public void Run(string row, string? argument, UserEvent by) => _seat?.Run(row, argument, by);

    public string? Add(SolveMacro macro, UserEvent by) => ShellAdapters.Steps.Host is not { } steps ? SessionRows.NoSession
        : macro.Refusal?.Why ?? RowWords.Plain(steps.Add(new RowStep("", RowStepKind.Macro, macro.Reference, macro.Name, (int)Math.Min(int.MaxValue, macro.Word?.Length ?? 0)) { Macro = macro.Record }, by));

    public string? Drop(string tile, UserEvent by) => Model?.Lifted(tile) is { } macro ? Add(macro, by) : RowWords.Plain(SolveMacros.NoMacro);

    public string? Write(string name, string text)
    {
        if (ShellAdapters.Services.Fresh(text) is { } why) return RowWords.Plain(why);
        _seat?.Frame.Say($"{name} is a new text in Write");
        return null;
    }

    public (bool Can, string? Change) Back => (_seat?.Feed.Last?.Desk.Undo != null, _change?.Words);
    public void TakeBack(UserEvent by) => _seat?.Run("desk.undo", null, by);

    public void Open(ShelfKind kind, string key, UserEvent by)
    {
        if (_seat is not { } seat) return;
        switch (kind)
        {
            case ShelfKind.Blocks or ShelfKind.Sets: seat.Frame.ShowPart(Parts.Locks); break;
            case ShelfKind.States when long.TryParse(key, out var entry): seat.Run(SolveHistory.ShowRow, SolveHistory.Of(entry), by); break;
            case ShelfKind.Tools or ShelfKind.OwnTools: seat.Run(OwnModules.OpenRow, null, by); break;
        }
    }

    /// <summary>The menu of a tile, in the window's one context menu, whose choice runs as every row does.</summary>
    public void Menu(string argument, Vector2 at)
    {
        if (_seat is { Frame.Keys: { } keys } seat && seat.Frame.Overlays.GetChildren().OfType<ContextMenuOverlay>().FirstOrDefault() is { } menu && Model?.Menu(argument) is { Count: > 0 } entries)
        {
            menu.Open(new ContextMenu(new RadialMenu("macro", "Macro", entries), null), keys, at);
        }
    }

    // ----- the rows of the command table -----

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat || _window is not { } window || Model is not { } macros)
        {
            return;
        }
        if (command == SolveMacros.OpenRow)
        {
            ShellAdapters.Reveal(seat, command, () => _window?.Shelf, Open, window.Shelf.Take);
            return;
        }
        if (Page(command, argument))
        {
            ShellAdapters.Reveal(seat, command, () => _window?.Shelf, Open, () => window.Shelf.Show(command));
            return;
        }
        if (command == SolveMacros.PhaseRow)
        {
            macros.Activate(argument);
            seat.Frame.Say(SolveMacroWords.Goes(macros.Active));
            return;
        }
        // Nothing is read while the shelf is closed, so it opens first. The row waits there for the reading, and runs once.
        if (macros.Opens(command, argument))
        {
            ShellAdapters.Reveal(seat, command, () => _window?.Shelf, Open, () => macros.Hold(command, argument, why =>
            {
                if (why is null) Carry(command, argument, asked);
                else Say(seat, command, why);
            }));
            return;
        }
        Carry(command, argument, asked);
    }

    private void Carry(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat || Model is not { } macros) return;
        // The keys on their way come first: what they did is in the receipts, and a row that they changed is not asked for.
        if (seat.Prepare() is { } busy)
        {
            Say(seat, command, busy);
            return;
        }
        bool crossing = command == SolveCrossing.OnRow && macros.Recordings.Capturing != null;
        string? crossingArg = argument;
        if (crossing) (command, argument) = (RecordingCall.Stop, SolveRecordings.RecPrefix + macros.Recordings.Capturing);
        SentCall Send(string row, string args, bool confirms) => seat.Send(row, args, asked is null ? null : asked with { Confirms = confirms });
        HostPreview? Preview() => seat.Library is { } library && library.PreviewState(seat.Host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(seat.Host)) : null;
        if (SolveMacros.OfBlock(argument))
        {
            macros.Change(argument!, (row, args) => Send(row, args, false), Preview);
            return;
        }
        var press = macros.Press(command, argument);
        if (press.Why is { } why)
        {
            Say(seat, command, why);
        }
        else if (press is { Row: { } row, Args: { } args })
        {
            var sent = Send(row, args, press.Confirms);
            if (macros.Sent(press, sent) is { } done)
            {
                seat.Frame.Say(done);
            }
            else if (press.Copy != null)
            {
                macros.Copied((of, with) => Send(of, with, false), Preview);
            }
            // A receipt says its own refusal.
            else if (sent.Receipt is null && macros.Refused is { } not)
            {
                Say(seat, row, not);
            }
            if (crossing && macros.Recordings.Capturing == null)
            {
                ShellAdapters.Crossing.Execute(SolveCrossing.OnRow, crossingArg, asked);
            }
        }
    }

    private static void Say(AdapterSeat seat, string row, string why) => seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
}
