using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 gap package 5: the orbits of the open solve over the two views. <see cref="SolveRail"/> has the rules, and
/// <see cref="OrbitRail"/> draws it as it draws the sample's.</summary>
internal interface IRailAdapter : IShellAdapter
{
    /// <summary>The parts `rail`, `map` and `handover` (<see cref="ShellParts"/>), or null where this window has no live solve. The rail is made
    /// first, with what the three of them share.</summary>
    IPartControl? Rail(ChromeFrame frame, CommandRegistry registry);
    OrbitRail? LiveRail { get; }
    IPartControl? Map { get; }
    IPartControl? HandOver { get; }

    /// <summary>The solver's own plan of the open solve, for every part that shows a text of it.</summary>
    OrbitPlan? Plan { get; }

    /// <summary>The solver chose the working orbit in another control: the rail asks and sends, as after a press on its cell.
    /// False where this start has no rail.</summary>
    bool Switch(int orbit);

    /// <summary>K2 gap package 6: the position that is chosen on the opened orbit's page, or null.</summary>
    OrbitPlace? Chosen { get; }

    /// <summary>Whether that position was chosen from the page's list, and not by a click on a piece in a view.</summary>
    bool Listed { get; }

    /// <summary>Escape closes the orbit's page that has the keyboard (<see cref="OrbitPageView.HasEscape"/>). False where it is not the page's.</summary>
    bool Escape();

    /// <summary>The orbits as the rail lays them out now, or null without a rail.</summary>
    IReadOnlyList<int>? Order { get; }
}

internal static partial class ShellAdapters
{
    public static IRailAdapter Rail { get; } = new RailAdapter();

    /// <summary>The one way in which a row of the solver brings into sight what it asks on or shows: first the place opens, then
    /// the row runs, and it runs once. open changes the panes as the window's own work, so nothing of it is kept as the solver's
    /// arrangement. Where the place stands in sight already, nothing opens. The window is laid out as after a key or a click
    /// (<see cref="ChromeFrame.RevealAndFocus"/>), and the control that had the keyboard keeps it. Where the place does not come
    /// into sight, the row does not run and says so.</summary>
    public static void Reveal(AdapterSeat seat, string row, Func<Control?> place, Action<ChromeFrame> open, Action then)
    {
        var frame = seat.Frame;
        bool seen() => place() is { } it && GodotObject.IsInstanceValid(it) && it.IsVisibleInTree();
        if (seen())
        {
            then();
            return;
        }
        var held = frame.GetViewport()?.GuiGetFocusOwner();
        // Only a refusal of this opening is its reason: the frame keeps the last one until a change is accepted.
        var earlier = frame.Model.Refusal;
        open(frame);
        var why = ReferenceEquals(frame.Model.Refusal, earlier) ? null : frame.Model.Refusal;
        Callable.From(() =>
        {
            if (!GodotObject.IsInstanceValid(frame) || !frame.IsInsideTree()) return;
            frame.Flush();
            if (held is not null && GodotObject.IsInstanceValid(held) && held.IsVisibleInTree() && frame.GetViewport().GuiGetFocusOwner() is null) held.GrabFocus();
            if (seen()) then();
            else frame.Say($"{seat.Registry.Commands[row].Label}: {why ?? NoRoom}", true);
        }).CallDeferred();
    }

    private const string NoRoom = "its panel cannot be opened now";

    /// <summary>A field takes the keys that come after the press which opened it.</summary>
    public static void Focus(Control field) => Callable.From(() =>
    {
        if (GodotObject.IsInstanceValid(field) && field.IsVisibleInTree()) field.GrabFocus();
    }).CallDeferred();

    /// <summary>Opens the steps of solving, where the draft and the list under the Target stand. A pane only moves: the draft and an
    /// open preview stay as they are.</summary>
    public static void OpenSteps(ChromeFrame frame) => frame.Model.Itself(() =>
    {
        if (frame.Model.FocusMode) frame.Model.SetFocusMode(false);
        if (frame.Model.PairMaximised) frame.Model.SetPairMaximised(false);
        if (frame.Model.IsOpen(SolvingSteps.Pane)) frame.Model.Bring(SolvingSteps.Pane);
        else new SolvingSteps(frame.Model).Show();
    });
}

/// <summary>Brings the receipts and at most one reading a frame to <see cref="SolveRail"/> and sends what a press comes to, by
/// the one way to the session (<see cref="SessionGate"/>). The same for the page of the opened orbit (<see cref="SolveOrbit"/>),
/// whose presses for a role go by the strip (<see cref="IStripAdapter.Name"/>).</summary>
internal sealed class RailAdapter : IRailAdapter, IRailHost, IHandHost, IPlanPicks
{
    private const string BackRow = "desk.undo", Review = "finish-", Solve = "solve";
    private SolveRail? _model;
    private OrbitRail? _rail;
    // The round of the ADR changes, P4: the solver's plan, its map with the page of any orbit, and the sheet after a finished one.
    private OrbitPlan? _plan;
    private OrbitMapView? _map;
    private SolveOrbit? _mapPage;
    private HandOver? _hand;
    private HandOverView? _sheet;
    private DeskChange? _desk;
    private SolveMoment? _moment;
    // The solve that was opened and not looked at yet, and the room that the window showed then: whether it opens with the map.
    private (string Opening, string Room)? _opens;
    // The readings of this frame: there is one at most.
    private int _reads;
    private AdapterSeat? _seat;
    private SolveOrbit? _page;
    private OrbitPageView? _view;
    // The pick in the views that the page has heard of.
    private (D02.ShellPick.Picked? Pick, int Click) _picked;

    public string? Missing => null;

    public OrbitPlace? Chosen => _rail?.IsVisibleInTree() == true ? _page?.Chosen : null;

    // The position that the last click in a view chose on the page, while it is the chosen one.
    private OrbitPlace? _clicked;

    public bool Listed => Chosen is { } place && place != _clicked;

    public IPartControl? Map => _map;
    public OrbitRail? LiveRail => _rail;
    public IPartControl? HandOver => _sheet;
    public OrbitPlan? Plan => _plan;

    public IPartControl? Rail(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps the size of its views, and its words.
        if (!D02.ShellJumble.Solving) return null;
        if (registry.Commands.ContainsKey(StatusPatterns.ProtectionRow)) registry.Relabel(SolveRail.MarkWords);
        if (registry.Commands.ContainsKey(PlanForm.SetRow) && registry.Commands.ContainsKey(PlanForm.TakeRow)) registry.Relabel(PlanWords.RowWords);
        // The order of the cells is the model's own table, which the host reads its puzzle from too.
        if (System.Environment.GetEnvironmentVariable("M600_ASSETS") is not { Length: > 0 } assets) return null;
        try
        {
            var table = SeedTable.Load(Path.Combine(assets, "seed_atlas.json"));
            _model = new SolveRail(table.Atlas, this);
            _page = new SolveOrbit(table, this, ShellAdapters.Strip.Name);
            _mapPage = new SolveOrbit(table, this, ShellAdapters.Strip.Name);
        }
        catch (Exception error)
        {
            GD.PushError($"the orbit rail has no table of the orbits: {error.Message}");
            return null;
        }
        _page.Changed += () => { if (Shows(_view)) _view!.Refresh(); };
        _rail = new OrbitRail(_model, () => frame.Tokens) { Opened = orbit => Page(frame, orbit) };
        _rail.OrderChanged += ShellAdapters.Macros.Redraw;
        var plan = _plan = new OrbitPlan(this);
        var page = _mapPage;
        var body = new OrbitPageView(page, () => frame.Tokens, Copies(frame));
        page.Changed += () => { if (Shows(body)) body.Refresh(); };
        var map = _map = new OrbitMapView(_model, _rail.Cells, plan, this, body, () => frame.Tokens);
        map.Opened += page.Open;
        _model.Partly = orbit => plan.Tile(orbit)?.Lock == OrbitLock.Partial;
        _model.Layers += () => frame.ShowPart(Parts.Locks);
        plan.Changed += _rail.Refresh;
        _rail.OrderChanged += map.Refresh;
        _rail.Elsewhere = () => map.Asks;
        _rail.Map += () => OpenMap(frame);
        _rail.Back!.Pressed += Back;
        map.Back.Pressed += Back;
        _desk = new DeskChange(row => registry.Commands.TryGetValue(row, out var command) ? command.Label : null);
        var hand = _hand = new HandOver(plan, this);
        var sheet = _sheet = new HandOverView(hand, plan, this, () => frame.Tokens);
        sheet.Map += () => OpenMap(frame);
        hand.Comes += () => frame.ShowPart(Parts.Handover);
        hand.Changed += () => { if (!hand.Open) frame.CloseLying(Parts.Handover); };
        return _rail;
    }

    private static Action<string> Copies(ChromeFrame frame) => text => { DisplayServer.ClipboardSet(text); frame.Say("Copied"); };

    // The map comes into sight where the room has its place, and the keyboard goes to its tiles.
    private void OpenMap(ChromeFrame frame)
    {
        frame.ShowPart(Parts.Map);
        Callable.From(() =>
        {
            if (!GodotObject.IsInstanceValid(frame) || !frame.IsInsideTree() || _map is not { } map) return;
            frame.Flush();
            if (!map.IsVisibleInTree()) return;
            frame.Choice.End();
            map.Take();
        }).CallDeferred();
    }

    // One change of the desk's history back, by the same row as the button of the steps.
    private void Back()
    {
        if (_seat is not { } seat) return;
        if (seat.Feed.Why(BackRow, null, seat.Waits()) is { } why) Say(BackRow, why);
        else if (seat.Feed.Args(BackRow) is { } args) seat.Send(BackRow, args, UserEvent.Click("orbits"));
    }

    public IReadOnlyList<int>? Order => _rail?.Cells().Select(cell => cell.Orbit).ToArray();

    // A question that nobody sees would wait on the rail and act later, so the rail comes into sight before anything is asked. It
    // heads the two views, which every layout shows, focus mode too: the window has only to be laid out.
    private void OnRail(string row, Action ask)
    {
        if (_seat is { } seat) ShellAdapters.Reveal(seat, row, () => _rail, _ => { }, ask);
    }

    private static bool Shows(OrbitPageView? view) => view is not null && GodotObject.IsInstanceValid(view) && !view.IsQueuedForDeletion();

    // One control while the cell is open, so the list and the text keep their place.
    private Control? Page(ChromeFrame frame, int orbit)
    {
        if (_page is not { } page) return null;
        page.Open(orbit);
        if (Shows(_view)) _view!.Refresh();
        else
        {
            var view = _view = new OrbitPageView(page, () => frame.Tokens, Copies(frame));
            // The rail puts it in after this call.
            Callable.From(() => { if (Shows(view)) view.TakeKeyboard(frame); }).CallDeferred();
        }
        return _view;
    }

    public bool Escape()
    {
        if (_seat != null && _map?.Escape() == true) return true;
        if (_seat is not { } seat || _rail is not { Expanded: not null } rail || !Shows(_view) || !_view!.HasEscape(seat.Frame)) return false;
        rail.Expand(null);
        return true;
    }

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model || _rail is not { } rail || _page is not { } page
            || _plan is not { } plan || _mapPage is not { } second || _hand is not { } hand)
        {
            return;
        }
        _seat = seat;
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Feed.Received += page.Take;
        seat.Feed.Closed += page.Close;
        seat.Feed.Received += plan.Take;
        seat.Feed.Closed += plan.Close;
        seat.Feed.Received += second.Take;
        seat.Feed.Closed += second.Close;
        seat.Feed.Received += hand.Take;
        seat.Feed.Closed += hand.Close;
        seat.Feed.Received += Heard;
        seat.Feed.Closed += Closed;
        seat.Frame.Rebuilt += rail.Refresh;
        seat.Frame.Recoloured += rail.Refresh;
        ShellAdapters.Lifecycle.ModeChanged += OnModeChanged;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Happened += happened =>
        {
            foreach (var one in happened)
                if (one is { Kind: SolveKind.OrbitFinished, Orbit: { } orbit })
                {
                    _model?.Done(one.Of, orbit);
                    _hand?.Finished(one);
                }
        });
        if (seat.Feed.Last is { } last)
        {
            model.Take(last);
            page.Take(last);
            plan.Take(last);
            second.Take(last);
            hand.Take(last);
            Heard(last);
        }
    }

    private void Heard(CommandReceipt receipt)
    {
        var was = _moment;
        _moment = receipt.Moment;
        if (was?.Workspace != _moment?.Workspace || was?.Opening != _moment?.Opening) _desk?.Due();
        if (_moment is { } now && now.Opening != was?.Opening && _seat is { } seat) _opens = (now.Opening, seat.Frame.Workspace);
    }

    private void Closed()
    {
        (_moment, _opens) = (null, null);
        _desk?.Forget();
        _map?.ClosePage(false);
    }

    public void Detach()
    {
        if (_seat is { } seat && _model is { } model && _rail is { } rail && _page is { } page)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Feed.Received -= page.Take;
            seat.Feed.Closed -= page.Close;
            if (_plan is { } plan && _mapPage is { } second && _hand is { } hand)
            {
                seat.Feed.Received -= plan.Take;
                seat.Feed.Closed -= plan.Close;
                seat.Feed.Received -= second.Take;
                seat.Feed.Closed -= second.Close;
                seat.Feed.Received -= hand.Take;
                seat.Feed.Closed -= hand.Close;
            }
            seat.Feed.Received -= Heard;
            seat.Feed.Closed -= Closed;
            seat.Frame.Rebuilt -= rail.Refresh;
            seat.Frame.Recoloured -= rail.Refresh;
            ShellAdapters.Lifecycle.ModeChanged -= OnModeChanged;
        }
        _model?.Close();
        _page?.Close();
        _plan?.Close();
        _mapPage?.Close();
        _hand?.Close();
        (_seat, _model, _rail, _map, _page, _view, _picked, _clicked) = (null, null, null, null, null, null, default, null);
        (_plan, _mapPage, _hand, _sheet, _desk, _moment, _opens, _reads) = (null, null, null, null, null, null, null, 0);
    }

    private void OnModeChanged(string? _, string? now)
    {
        if (now is SolveCrossing.JumbleOn or SessionLifecycle.Jumbling)
        {
            _page?.Open(null);
            _rail?.Expand(null);
        }
    }

    /// <summary>At most one reading, after the frame is submitted, and none while the rail is out of sight, a turn moves or a
    /// key is on its way or waits for its turn.</summary>
    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _page is not { } page) return;
        // The plan comes after the rail's own numbers, then the sheet and the map's page, and the page's list last.
        _reads = 0;
        var idle = !(D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
        bool mapSeen = _map?.IsVisibleInTree() == true, seen = mapSeen || _rail?.IsVisibleInTree() == true;
        _model?.Step(seen, !idle);
        if (_reads == 0) _plan?.Step(seen || _hand?.Waits == true || _opens != null, !idle);
        if (idle) { Opens(seat); _hand?.Step(Busy(seat)); }
        if (_reads == 0) _mapPage?.Step(mapSeen, !idle);
        if (_reads == 0 && idle && seen && _moment is { } at) _desk?.Step(this, at);
        ShowBack(seat);
        var first = _reads > 0;
        if (_rail?.Expanded is null) page.Open(null);
        if (page.Orbit is not { } orbit) return;
        var waits = D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;
        if (page.Chosen != _clicked) _clicked = null;
        if (!waits) Follow(page, orbit);
        page.Step(_rail?.IsVisibleInTree() == true, waits || first);
    }

    // A sticker that the solver picks in a view chooses its place on the page, where that is one of the opened orbit. A pick of an
    // older picture names none.
    private void Follow(SolveOrbit page, int orbit)
    {
        var heard = (D02.ShellPick.Selection, D02.ShellPick.Clicks);
        if (heard == _picked || ShellAdapters.Strip.Places() is not { } places) return;
        // The state of the picture that was clicked may be read a frame later.
        if (heard.Selection?.Revision > (ulong)D02.ShellJumble.Feed.State.Revision) return;
        _picked = heard;
        page.Pick(_picked.Pick is { Slot: { } slot } now && now.Revision == (ulong)D02.ShellJumble.Feed.State.Revision && places.Position((int)slot) is { } at && places.Orbit(at) == orbit
            ? new OrbitPlace(at, (int)now.Piece) : null);
        _clicked = page.Chosen;
    }

    public bool Handles(string command, string? argument) => _seat != null && (command is SolveRail.SwitchRow or SolveRail.LockRow or SolveRail.UnlockRow
        // The key of the Target is the page's while a position is chosen from its list. A piece clicked in a view goes home itself.
        or PlanForm.SetRow or PlanForm.TakeRow
        || command == SolveStrip.TargetRow && argument == null && Listed);

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession
        : command == PlanForm.SetRow ? _moment is null ? SessionRows.NoSession : null
        : command == PlanForm.TakeRow ? _moment is null ? SessionRows.NoSession : _hand?.Open == true ? null : "it comes after a finished orbit"
        : model.Why(command, argument);

    /// <summary>A typed row, for the orbit that it names: the question stands on the rail, as after a press there.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == SolveStrip.TargetRow) _page?.Target();
        if (_seat is { } seat && command == PlanForm.SetRow) OpenMap(seat.Frame);
        if (_seat is { } window && command == PlanForm.TakeRow)
        {
            window.Frame.ShowPart(Parts.Handover);
            _sheet?.Take();
        }
        if (SolveRail.Named(argument) is not { } orbit) return;
        if (command == SolveRail.SwitchRow) Switch(orbit);
        else OnRail(command, () => _model?.Lock(orbit, command == SolveRail.LockRow));
    }

    public bool Switch(int orbit)
    {
        if (_seat is null || _model is null) return false;
        OnRail(SolveRail.SwitchRow, () => _model?.Press(orbit));
        return true;
    }

    string? IRailHost.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    SentCall IRailHost.Send(string row, string args, bool confirms) => _seat is { } seat
        ? seat.Send(row, args, UserEvent.Click("orbit rail") with { Confirms = confirms }) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    public void Say(string row, string why)
    {
        if (_seat is { } seat) seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
    }

    // ----- the plan -----

    string? IPlanHost.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    SentCall IPlanHost.Send(string row, string args, string expect) => _seat is { } seat
        ? seat.SendOn(row, args, UserEvent.Click("orbit plan"), expect) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    Unsent IPlanHost.Unsent => ShellAdapters.Unsent;

    public void Say(string words) => _seat?.Frame.Say(words, true);

    void IHandHost.Lock(int orbit) => _model?.Lock(orbit, true);

    /// <summary>The macro that the solver took over is the chosen one in the Library, by the row that every press there sends. The Library's
    /// search has the keyboard then, where Shift+Enter previews the chosen macro. A tool that is a module has nothing to choose there.</summary>
    void IHandHost.Chosen(PlanTool tool)
    {
        if (_seat is not { } seat || tool is not { Record: not null, Version: { } version }) return;
        seat.Run(SolveMacros.SelectRow, $"{LibraryModel.PreviewArgument}{SolveMacroWords.Number(version)}:{tool.Name}", UserEvent.Click("orbit plan"));
        seat.Run(SolveMacros.OpenRow, null, UserEvent.Click("orbit plan"));
    }

    // What the sheet does not come over: a turn or a preview that the solver has not answered, and a text that they are writing.
    private static bool Busy(AdapterSeat seat) => ShellAdapters.Steps.Loose || ShellAdapters.Steps.Model?.Preview != null || D02.ShellPreview.InViews
        || seat.Frame.OpenOverlay != null || seat.Frame.GetViewport()?.GuiGetFocusOwner() is LineEdit { } or TextEdit;

    private void ShowBack(AdapterSeat seat)
    {
        bool can = seat.Feed.Last?.Desk.Undo != null;
        if (_shownBack == (can, _desk?.Words)) return;
        _shownBack = (can, _desk?.Words);
        _rail?.Back?.Show(can, _desk?.Words);
        _map?.Back.Show(can, _desk?.Words);
    }
    private (bool, string?) _shownBack;

    /// <summary>A solve that has a finished orbit opens in Review with the map and the line for tomorrow before the puzzle (ADR-D01.88), and every
    /// other one in Solve. It is asked once, when the host has told the counts. The layout is the window's own, so nothing goes to the host and the
    /// solve's clock waits for the first act.</summary>
    private void Opens(AdapterSeat seat)
    {
        if (_opens is not var (opening, room) || _plan is not { Now: true, Shown: { } plan } || _moment is not { } now) return;
        _opens = null;
        var frame = seat.Frame;
        // The solver went to another room meanwhile, or a run that is measured has its own.
        if (now.Opening != opening || frame.Workspace != room || WindowInput.Measured) return;
        int? finished = plan.Tiles.All(tile => tile.Left != null) ? plan.Tiles.Count(tile => tile.Left == 0) : null;
        if (finished > 0) frame.Needs?.Reach(Parts.Map);
        if (MapFirst.Opens(finished, now.Mode != SolveCrossing.JumbleOff, ShellAdapters.Lifecycle.Open.Practice))
        {
            frame.SelectWorkspace(Review);
            frame.ShowPart(Parts.Map);
        }
        else if (room == Review) frame.SelectWorkspace(Solve);
    }

    // ----- what the fields of the plan take -----

    (PlanTool? Tool, string? Why) IPlanPicks.Chosen() => _moment is not { } at ? (null, SessionRows.NoSession) : Read(SolveRequests.Selected, at) switch
    {
        SolveTold<SolveChoice> { Value: { Macro: { } macro } } => (PlanTool.Macro(macro.Record, macro.Version), null),
        SolveTold<SolveChoice> { Value: var choice } => (null, choice.Gone?.Why ?? SolveMacros.NeedsMacro),
        SolveUntold<SolveChoice> { Reason: var reason } => (null, reason.Why),
        _ => (null, SolveRail.NotRead),
    };

    (PlanBuffers? Pair, string? Why) IPlanPicks.Pair() => _moment is not { } at ? (null, SessionRows.NoSession) : Read(SolveStripRequests.Roles, at) switch
    {
        SolveTold<StripRoles> { Value: { A: { } a, B: { } b } } => (new PlanBuffers(a.Position, b.Position), null),
        SolveTold<StripRoles> => (null, "name buffer A and buffer B first"),
        SolveUntold<StripRoles> { Reason: var reason } => (null, reason.Why),
        _ => (null, SolveRail.NotRead),
    };

    IReadOnlyList<PlanTool> IPlanPicks.Own => ShellAdapters.Modules.Names().Select(PlanTool.Own).ToArray();

    // A tile of the shelf says "macro:version:name", and a row of the Library the macro's typed reference.
    PlanTool? IPlanPicks.Tool(string dragged)
    {
        foreach (var name in ShellAdapters.Macros.KnownNames())
        {
            if (dragged != SixCsService.Reference("macro", name) && !(dragged.StartsWith(LibraryModel.PreviewArgument, StringComparison.Ordinal) && dragged.EndsWith(":" + name, StringComparison.Ordinal))) continue;
            if (ShellAdapters.Macros.Macro("macro/" + name) is { } macro) return PlanTool.Macro(macro.Record, macro.Version);
        }
        return null;
    }

    // A piece that is carried out of a view is carried as the sticker under the hand: its place now is the buffer's.
    int? IPlanPicks.Place(string dragged) => dragged.StartsWith("sticker(", StringComparison.Ordinal) && int.TryParse(dragged.AsSpan(8, dragged.Length - 9), out int slot)
        ? ShellAdapters.Strip.Places()?.Position(slot) : null;

    void IPlanPicks.Say(string why) => Say(PlanForm.SetRow, why);

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes
    /// over to it before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat)
        {
            return request.Failed(SessionRows.NoSession);
        }
        _reads++;
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }
}
