using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static StepsAdapter Steps { get; } = new();
}

/// <summary>The round of the ADR changes, P1: the one way to turn, and the row of steps. <see cref="StepsModel"/> has the rules. This class
/// brings it the keys, the seven grips, the ring and the receipts, sends what it asks for by the one way to the session
/// (<see cref="SessionGate"/>), and draws the shadow of a turn that no step stands before. The shadow of a longer row is the session's own
/// preview, which <see cref="D02.ShellPreview"/> draws and says when it stands.</summary>
internal sealed class StepsAdapter : IShellAdapter, IStepsSession
{
    public const string EmptyRow = "operation.new", LastRow = StepsModel.LastRow, OtherWayRow = "twist.inverse.toggle";
    private const string NotHere = "it is off in this run";

    private readonly TurnGhost<HostLibrary.TwistRow> _ghost = new();
    private StepsModel? _model;
    private StepsRowView? _view;
    private CapGrips? _grips;
    private DeskChange? _desk;
    private AdapterSeat? _seat;
    private SolveMoment? _moment;
    // The press behind each act of the row: what waits for a picture is sent some frames later, and is the act of that press still.
    private ConditionalWeakTable<UserEvent, object> _presses = new();
    // The held cap without Jumble.
    private readonly TurnCap _cap = new();
    // What the last step drew of the loose step, and how much of it: the next step knows that a frame showed it.
    private ulong? _drew;
    private float _phase = 1;
    private (int Cell, int Item, ulong Revision)? _none;
    /// <summary>The cap of the turn that is drawn alone, and the pieces that it carries, one byte each; null while none is.</summary>
    public (int Cap, byte[] Pieces)? Carried { get; private set; }
    private bool _byHand, _again, _otherWay, _unread;
    private Func<string, bool>? _held;
    private ulong _adopted;
    private (int Cell, int Item, ulong Revision, HostLibrary.TwistRow? Row)? _handRow;
    // The turns of the held cap for its grips, read one a frame, and its corners.
    private (int Cap, ulong Revision, string Locks) _shapesOf = (-1, 0, "");
    private readonly Dictionary<int, TurnShape?> _shapes = new();
    private (int Cap, int[] Slots, double[][] Points)? _corners;
    private object? _shown;

    public string? Missing => null;

    /// <summary>The one host of the steps, for the dial, the stencil and the shelf; null where the window has no live solve.</summary>
    public IStepsHost? Host => _model;

    /// <summary>The model, for the slider and Commit (P2).</summary>
    public StepsModel? Model => _model;
    /// <summary>What the pair of views needs to know of the row.</summary>
    public PairRow? PairRow => _model is { } model && _seat != null ? new(model.Shadow, model.State, model.Preview, model.Busy, model.Refusal) { Led = _grips?.Hand is { } hand && hand.Revision == _adopted } : null;
    /// <summary>The steps are in sight.</summary>
    public bool Seen => _view is { } view && GodotObject.IsInstanceValid(view) && view.IsVisibleInTree();

    /// <summary>Yes to the row, or to its first turns, from the one press that commits what the views show.</summary>
    public string? Make(UserEvent asked, int? first)
    {
        if (_model is not { } model) return SessionRows.NoSession;
        Pressed(asked);
        return model.Make(asked, first);
    }

    /// <summary>Whether a turning key is the row's. A run that is measured or brings its own session keeps the keys' direct way.</summary>
    public bool Takes => _model != null && _seat != null && !WindowInput.Measured;

    /// <summary>What of the row is not kept, so that the next Esc is its own (<see cref="EscOrder"/>).</summary>
    public bool Loose => Takes && (_grips?.Holds == true || _model!.HasLoose);

    /// <summary>What a close of the window or a switch of the solve would lose: with Jumble on the steps live in the window alone.</summary>
    public IReadOnlyList<(string Name, string Of)> Unkept => Jumbled && _model?.Row.Steps.Count is { } count and > 0
        ? [("Steps: a row that is not made", count == 1 ? "1 step" : count.ToString("N0", System.Globalization.CultureInfo.InvariantCulture) + " steps")] : [];

    /// <summary>The preview that stands is the row's own, so it holds back no turn.</summary>
    public bool OwnPreview => _model?.Preview != null;

    /// <summary>The receipt that came last made the first turns of the row, which left it with them.</summary>
    public bool TookPart { get; private set; }

    /// <summary>The turn that the ring points at, which is drawn in place of the loose step; and whether it has no picture.</summary>
    public (int Cell, int Item)? Pointed { get; set; }
    public bool PointedAtNone { get; private set; }

    /// <summary>What stands in the part's column until its own part is built: the Target above the rows.</summary>
    public Control? Above { get; set; }

    public IPartControl? Part(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps the size of its views.
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        string? label(string row) => registry.Commands.TryGetValue(row, out var command) ? command.Label : null;
        var model = _model = new StepsModel(this);
        var desk = _desk = new DeskChange(label);
        ShellAdapters.Draft.Make(label);
        return _view = new StepsRowView(model, () => frame.Tokens, () => (_seat is { } seat && (Jumbled ? model.CanBackHere : seat.Feed.Last?.Desk.Undo != null), Jumbled ? null : desk.Words), Above);
    }

    public void Attach(AdapterSeat seat)
    {
        if (_model is not { } model || _view is null || seat.Library is null || seat.Host == IntPtr.Zero) return;
        _seat = seat;
        _view.Drops = ShellAdapters.Macros.Drop;
        seat.Feed.Received += Take;
        seat.Feed.Closed += Closed;
        // The key that shows the row again is no key while a text has the focus.
        var held = _held = seat.Frame.KeyHeldBack;
        seat.Frame.KeyHeldBack = key => held?.Invoke(key) == true || DraftLine.InText(seat.Frame, key);
        var grips = _grips = new CapGrips(() => seat.Frame.Tokens);
        seat.Frame.OnViews.AddChild(grips);
        seat.Frame.OnViews.MoveChild(grips, 0);
        grips.Put += (cap, item) => Put(cap, item, UserEvent.Click("grip"));
        grips.Led += (cap, item, degrees) => Put(cap, item, UserEvent.Click("grip"), degrees);
        if (seat.Feed.Last is { } last) Take(last);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Take;
            seat.Feed.Closed -= Closed;
            seat.Frame.KeyHeldBack = _held;
        }
        // The host ends: no call of it from here on.
        _seat = null;
        _model?.Close();
        _ghost.Clear();
        _shapes.Clear();
        (_model, _view, _grips, _desk, _moment, _corners, _shown, _drew, _none, _handRow, Above, Pointed) = (null, null, null, null, null, null, null, null, null, null, null, null);
        _cap.Open(D02.ShellPick.Made); Carried = null;
        (_phase, _byHand, _again, _otherWay, _unread, PointedAtNone, TookPart, _held, _shapesOf) = (1, false, false, false, false, false, false, null, (-1, 0, ""));
    }

    private bool Jumbled => _moment?.Mode == SolveCrossing.JumbleOn;

    private void Take(CommandReceipt receipt)
    {
        var was = _moment;
        _moment = receipt.Moment;
        // Another solve has another cap under the hand, and other locks give a turn another picture.
        if (was?.Opening != _moment?.Opening) { _cap.Open(D02.ShellPick.Made); _otherWay = false; }
        if (was?.Protection != _moment?.Protection) _again = true;
        if (was?.Workspace != _moment?.Workspace || was?.Opening != _moment?.Opening) _desk?.Due();
        TookPart = _model?.MakesPart == true && receipt is { Row: PreviewWords.CommitRow, Outcome: CommandOutcome.Committed };
        _model?.Take(receipt);
    }

    private void Closed()
    {
        _moment = null;
        _desk?.Forget();
        _model?.Close();
    }

    // ----- the turns -----

    /// <summary>The cap that a key turns: the one that Jumble's grip holds, or without Jumble the one of <see cref="TurnCap"/>.</summary>
    private (int? Cap, string? Why) Held()
    {
        if (Jumbled) return D02.ShellGrip.Model.Ready ? (D02.ShellGrip.Model.Cap, null) : (null, TurnCap.None);
        return _cap.Of(D02.ShellPick.CapAt(_adopted), D02.ShellPick.Made);
    }

    /// <summary>A turning key went down (Shell.SendTurn). One that repeats because it is held never comes here. ofClick: it was for the piece of a
    /// click that was on its way (<see cref="MotionKey.OfClick"/>).</summary>
    public void Key(string chord, int item, int? ofClick = null)
    {
        if (ofClick is { } click && click != D02.ShellPick.Count) { Say(StepsModel.TurnRow, Presses.ClickMoved); return; }
        var (held, why) = Held();
        if (held is { } cap) Turn(cap, item, UserEvent.Key(chord));
        else Say(StepsModel.TurnRow, why ?? TurnCap.None);
    }

    /// <summary>The turn of a key or of a held seat's key, the other way round while that is asked for.</summary>
    public void Turn(int cap, int item, UserEvent asked) => Put(cap, _otherWay ? StepTurns.Undoes(item) : item, asked);

    /// <summary>One turn from any input: a loose step, or yes to the one that stands. led: a hand led it so far, and that is never a yes.</summary>
    public void Put(int cap, int item, UserEvent? asked, double? led = null)
    {
        if (_model is not { } model || _seat is not { } seat) return;
        if (!Takes) { Say(StepsModel.TurnRow, NotHere); return; }
        if (asked is null) { Say(StepsModel.TurnRow, SessionGate.SolverOnly); return; }
        // The turn that Local's slice shows, or has checked and offers to Enter, is another one: this press is the newer, so Enter is its.
        D02.ShellSlice.Escape();
        _cap.Turned(cap, D02.ShellPick.Made);
        Pressed(asked);
        var turn = StepTurns.Of(cap, item);
        if ((led is { } degrees ? model.Lead(turn, asked, degrees) : model.Put(turn, asked)) is { } why) Say(StepsModel.TurnRow, why);
    }

    /// <summary>Esc, or a press beside the ring: what of the row is not kept goes, and the hand lets go of its grip first.</summary>
    public bool Escape() => Takes && (_grips?.LetGo() == true || _model!.Drop());

    /// <summary>Enter in a view is about Local's own turn now, and not about the row.</summary>
    public bool EnterIsLocals => _model is { } model && D02.ShellSlice.HasEnter(_adopted, !model.Row.IsEmpty || model.Busy);

    private void Pressed(UserEvent asked)
    {
        if (_seat?.Pressed() is { } at and not 0) _presses.AddOrUpdate(asked, at);
    }

    // ----- the rows of the command table -----

    public bool Handles(string command, string? argument) => _seat != null && _model is { } model && command switch
    {
        StepsModel.KeepRow or PreviewWords.BuildRow => argument == null,
        StepsModel.EditRow => argument is null or SolveDraft.TakesBack,
        EmptyRow or LastRow or OtherWayRow => true,
        // What stands in the views is committed there (ShellAdapters.Preview.cs). This is for a row that has no picture yet.
        PreviewWords.CommitRow => true,
        _ => false,
    };

    public string? Unavailable(string command, string? argument) => _model is not { } model || _moment is null ? SessionRows.NoSession : command switch
    {
        StepsModel.KeepRow => model.HasLoose ? null : StepsModel.NoLoose,
        PreviewWords.BuildRow or EmptyRow => model.Row.Steps.Count > 0 ? null : StepsModel.Nothing,
        LastRow => model.CanLast ? null : StepsModel.NoLast,
        StepsModel.EditRow when argument != null => model.CanLast ? null : StepsModel.NoLast,
        PreviewWords.CommitRow => model.Row.IsEmpty && !model.Busy ? StepsModel.Nothing : null,
        _ => null,
    };

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_model is not { } model || _seat is not { } seat) return;
        if (command == StepsModel.EditRow && argument is null)
        {
            ShellAdapters.Reveal(seat, command, () => _view, ShellAdapters.OpenSteps, () => _view?.Take());
            return;
        }
        if (command == OtherWayRow)
        {
            _otherWay = !_otherWay;
            seat.Frame.Say(_otherWay ? "The turning keys turn the other way, until this is pressed again" : "The turning keys turn their own way again");
            return;
        }
        if (asked is null) { Say(command, SessionGate.SolverOnly); return; }
        Pressed(asked);
        var why = command switch
        {
            StepsModel.KeepRow => model.Keep(asked),
            PreviewWords.BuildRow => model.Look(asked),
            EmptyRow => model.Empty(asked),
            PreviewWords.CommitRow => Make(asked, null),
            _ => model.Last(asked),
        };
        if (why != null) Say(command, why);
    }

    // ----- the session -----

    string? IStepsSession.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    /// <summary>A row goes the way of every row, as the act of the press that it is for.</summary>
    public SentCall Send(string row, string args, UserEvent? asked)
    {
        if (_seat is not { } seat) return new SentCall(SentState.NotSent, Why: SessionRows.NoSession);
        if (seat.Registry.Commands.TryGetValue(row, out var command) && D02.ShellExplore.State.Gate(command) is { } paused) return new SentCall(SentState.NotSent, Why: paused);
        SentCall? sent = null;
        PairStand? stood = row == PreviewWords.BuildRow ? D02.ShellPreview.Stand : null;
        // The row's preview is committed by the one call that holds the host's digest against the one that it named.
        void Go() => sent = D02.ShellPreview.Make(row, args, () => seat.Send(row, args, asked));
        if (asked != null && _presses.TryGetValue(asked, out var at)) seat.AsPress((long)at, Go); else Go();
        seat.Follow();
        if (stood is { } made) D02.ShellPreview.Pair?.Requested(sent, made);
        // The shadow showed the turn on its way, so its commit moves nothing once more.
        if (row == JumbleTurnRow.Row)
        {
            if (sent!.Receipt is { Outcome: CommandOutcome.Committed } done) D02.ShellTurn.Committed(done.EngineRevision, true); else D02.ShellTurn.Refused();
        }
        return sent!;
    }

    string? IStepsSession.Run(string row, UserEvent asked)
    {
        if (_seat is not { } seat) return SessionRows.NoSession;
        if (seat.Feed.Why(row, null, seat.Waits()) is { } why) return why;
        return seat.Feed.Args(row) is { } args ? RowWords.Plain(SolveHistory.NotRun(Send(row, args, asked))) : StepsModel.NoBack;
    }

    /// <summary>The row makes what counts as shown, and that is what both views have shown.</summary>
    HostPreview? IStepsSession.Preview() => _seat is { Library: { } library } seat && library.PreviewState(seat.Host) == HostLibrary.Ok ? D02.ShellPreview.Judged(HostPreview.Read(library.Answer(seat.Host))) : null;

    string? IStepsSession.Result(ulong preview) => _seat is { Library: { } library } seat && library.PreviewResult(seat.Host, preview) == HostLibrary.Ok ? library.Answer(seat.Host) : null;

    (string Name, long? Turns)? IStepsSession.Macro(string record) => ShellAdapters.Macros.Macro(record) is { } macro ? (macro.Name, macro.Word?.Length) : null;

    // The host writes the number out as the menu's own binding (turns.rs, expand_menu_turn).
    string IStepsSession.Letter(int item) => item.ToString(System.Globalization.CultureInfo.InvariantCulture);

    public void Say(string row, string why)
    {
        if (_seat is { } seat) seat.Frame.Say($"{(seat.Registry.Commands.TryGetValue(row, out var command) ? command.Label : row)}: {RowWords.Plain(why)}", true);
    }

    public void Tell(string words) => _seat?.Frame.Say(words);

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes over to it
    /// before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat) return request.Failed(SessionRows.NoSession);
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }

    // ----- each frame -----

    /// <summary>The macros of the row may have their names now.</summary>
    public void Redraw() => _view?.Again();

    public void Step(ulong adopted)
    {
        _adopted = adopted;
        if (_seat is not { Library: { } library } seat || _model is not { } model) return;
        // What the last step drew stood in the frame that has just been shown, unless both views still had another preview there.
        if (_drew is { } edition && D02.ShellPreview.StateInViews) { _drew = null; model.Drawn(edition); }
        var waits = D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;
        model.Step(adopted, waits);
        Draw(seat, library, model, adopted);
        ShowGrips(seat, library, model, adopted, waits);
        if (!waits && !Jumbled && _moment is { } present && _view is { } view && view.IsVisibleInTree() && _desk?.Step(this, present) == true) view.Again();
    }

    private static double Now => Time.GetTicksUsec() / 1e6;

    private HostLibrary.TwistRow? Row(AdapterSeat seat, HostLibrary library, int cell, int item, ulong adopted)
    {
        int code = library.TurnTransform(seat.Host, (uint)cell, (ulong)item, out var row, out var revision);
        // The host is at another state than the picture: that says nothing of the turn, and it is asked again.
        _unread = seat.Follow() || code != HostLibrary.Ok || revision != adopted;
        return _unread ? null : row;
    }

    private void Clear(AdapterSeat seat, HostLibrary library)
    {
        library.SetTransform(seat.Host, 0, null, 0, null, 0);
        (_phase, Carried) = (1, null);
    }

    // The one turn that is drawn on its way: under the hand, else where the ring points, else the loose step that stands alone.
    private void Draw(AdapterSeat seat, HostLibrary library, StepsModel model, ulong adopted)
    {
        PointedAtNone = false;
        if (!D02.ShellTurn.Runs && _grips?.Hand is { } hand && hand.Revision == adopted)
        {
            if (_handRow is not { } had || (had.Cell, had.Item, had.Revision) != (hand.Cap, hand.Item, adopted)) _handRow = had = (hand.Cap, hand.Item, adopted, Row(seat, library, hand.Cap, hand.Item, adopted));
            if (_unread) (_unread, _handRow) = (false, null);
            if (had.Row is not { } led) return;
            _ghost.Clear();
            library.SetTransform(seat.Host, led.Revision, led.Plane, -(float)(hand.Degrees * Math.PI / 180), led.Moving, (float)(1 - hand.Done));
            (_byHand, _phase, Carried) = (true, 1, (hand.Cap, led.Moving));
            return;
        }
        var shadow = model.Shadow is { Preview: null } alone && alone.Revision == adopted ? alone : null;
        var (drawn, loose) = StepTurns.Drawn(Pointed, shadow);
        var aimed = D02.ShellTurn.Runs || D02.ShellSlice.Previews || _again ? null : drawn;
        _again = false;
        if (aimed is null && _byHand) Clear(seat, library);
        _byHand = false;
        if (aimed is null && _ghost.Of is null) return;
        double way = loose ? shadow!.Degrees : 0;
        var (seconds, curve) = D02.ShellTurn.MotionRow?.Invoke(aimed is { } turn && StepTurns.Half(turn.Item) ? MotionUses.HalfTurn : "twist.preview") ?? (0, []);
        // A hand brought it there already.
        if (way != 0) seconds = 0;
        bool none = _ghost.Step(aimed, adopted, Now, seconds, time => MotionTable.Ease(curve, time), (cell, item) => Row(seat, library, cell, item, adopted), (row, phase) =>
        {
            if (row is null) { Clear(seat, library); return; }
            library.SetTransform(seat.Host, row.Revision, row.Plane, -(float)(TurnWay.Degrees(row.Angle * 180 / Math.PI, way) * Math.PI / 180), row.Moving, phase);
            (_phase, Carried) = (phase, _ghost.Of is { } of ? (of.Cell, row.Moving) : null);
            // Its commit says what it moved for as long as nothing else is done.
            if (loose && _ghost.Of is { } step) D02.ShellPreview.TurnDrawn(step.Cell, step.Item, row.Revision, row.Moving);
        });
        if (_unread) { (_unread, _again) = (false, true); return; }
        if (none) _none = _ghost.Of; else if (_none != _ghost.Of) _none = null;
        if (Pointed is not null) PointedAtNone = none;
        if (!loose || shadow is null || aimed is null || model.State != ShadowState.Waits) return;
        if (_none is not null)
        {
            // The host says which layers hold it, or what crosses the cut; the line and the outlines in the views are of that.
            bool told = library.TurnHeld(seat.Host, (uint)aimed.Value.Cap, (ulong)aimed.Value.Item) == HostLibrary.Ok; string? answer = told ? library.Answer(seat.Host) : null;
            if (seat.Follow()) return;
            if (answer != null) D02.ShellPreview.TurnHeld(answer, StepTurns.Name(aimed.Value.Cap, aimed.Value.Item), aimed.Value.Cap);
            var (why, held) = Refusal();
            model.NotDrawn(shadow.Edition, why, held);
        }
        else if (_phase < 1) _drew = shadow.Edition;
    }

    // Why the host has no picture of the turn. Without Jumble only a lock takes it from a turn, and the closed layers are read for their
    // names. With Jumble the cap may be blocked as well, and the host does not say which of the two it is.
    private (string Why, bool Held) Refusal()
    {
        if (Jumbled) return (StepsModel.NotHere, false);
        var closed = _moment is { } at ? (Read(LockRequests.Layers, at) as SolveTold<LockList> ?? Read(LockRequests.Orbits, at) as SolveTold<LockList>)?.Value : null;
        return (StepsModel.LockedBy(closed?.Layers.Where(layer => layer.On).Select(layer => layer.Name).ToArray() ?? []), true);
    }

    // ----- the seven grips -----

    private void ShowGrips(AdapterSeat seat, HostLibrary library, StepsModel model, ulong adopted, bool waits)
    {
        if (_grips is not { } grips || !GodotObject.IsInstanceValid(grips)) return;
        (int Cap, int Item)? loose = model.Row.Loose is { } step ? StepTurns.Read(step.Word, Jumbled) : null;
        int? cap = !Takes || _moment is null ? null : Jumbled ? Held().Cap : _cap.Shown(D02.ShellPick.CapAt(adopted), D02.ShellPick.Made) ?? loose?.Cap;
        if (cap is null && loose is null || (ShellAdapters.Piece as PieceAdapter)?.Places is not { } places)
        {
            if (_shown != null) grips.Show(0, adopted, [], null, null);
            _shown = null;
            return;
        }
        var (views, panes, _) = seat.Panes(places);
        if (cap is { } held) Shapes(seat, library, held, adopted, waits || grips.Holds);
        string? sign = loose is null || model.State == ShadowState.None ? null : Sign(model, StepTurns.Name(loose.Value.Cap, loose.Value.Item));
        object now = (views, cap, adopted, _shapes.Count, loose, sign, seat.Frame.Size);
        if (now.Equals(_shown)) return;
        _shown = now;
        var turns = _shapes.Values.OfType<TurnShape>().ToArray();
        grips.Show(cap ?? 0, adopted, panes.Select(pane => new CapGrips.Seen(pane.Name, pane.Rect, cap is { } at ? Grips(places, at, pane, turns) : [])).ToArray(), loose, sign);
    }

    private static string Sign(StepsModel model, string turn) => model.State switch
    {
        ShadowState.Waits => turn, ShadowState.Held => turn + ": locked", ShadowState.Refused => turn + ": not here",
        _ => turn + (model.Row.Steps.Count == 0 ? ": the same again makes it" : ": the same again keeps it"),
    };

    // What the turns of the cap are, one question a frame. Without Jumble only a lock makes another answer of it.
    private void Shapes(AdapterSeat seat, HostLibrary library, int cap, ulong adopted, bool waits)
    {
        var of = (cap, Jumbled ? adopted : 0, $"{_moment!.Opening} {_moment.Mode} {_moment.Protection}");
        if (_shapesOf != of) { _shapesOf = of; _shapes.Clear(); }
        if (waits || _shapes.Count >= StepTurns.Full) return;
        int item = _shapes.Count + 1;
        int code = library.TurnTransform(seat.Host, (uint)cap, (ulong)item, out var row, out var revision);
        if (seat.Follow() || code != HostLibrary.Ok || revision != adopted) return;
        _shapes[item] = row is null ? null : new TurnShape(item, row.Plane.Take(4).Select(x => (double)x).ToArray(), row.Plane.Skip(4).Select(x => (double)x).ToArray(), row.Angle);
    }

    private IReadOnlyList<GripPlace> Grips(CorePlaces places, int cap, D02.ShellGrip.GripPane pane, IReadOnlyList<TurnShape> turns)
    {
        if (_corners is not { } corners || corners.Cap != cap)
        {
            int[] slots = CapGripPlaces.CornersOf(places, cap);
            _corners = corners = (cap, slots, slots.Select(slot => places.Home(slot, 1)).ToArray());
        }
        (double, double)? Drawn(int slot) => places.Seen(slot, pane.View) is { Kind: not PlaceKind.None } at ? (pane.Rect.Position.X + at.X * pane.Rect.Size.X, pane.Rect.Position.Y + at.Y * pane.Rect.Size.Y) : null;
        return CapGripPlaces.Of(corners.Points, corners.Slots.Select(Drawn).ToArray(), turns).Where(grip => pane.Rect.HasPoint(new Vector2((float)grip.X, (float)grip.Y))).ToArray();
    }
}
