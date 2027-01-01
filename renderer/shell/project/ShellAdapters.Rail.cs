using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 gap package 5: the orbits of the open solve over the two views. <see cref="SolveRail"/> has the rules, and
/// <see cref="OrbitRail"/> draws it as it draws the sample's.</summary>
internal interface IRailAdapter : IPartAdapter
{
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
internal sealed class RailAdapter : IRailAdapter, IRailHost
{
    private SolveRail? _model;
    private OrbitRail? _rail;
    private OrbitMapPane? _map;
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

    public Control? Part(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps the size of its views, and its words.
        if (!D02.ShellJumble.Solving) return null;
        if (registry.Commands.ContainsKey(StatusPatterns.ProtectionRow)) registry.Relabel(SolveRail.MarkWords);
        // The order of the cells is the model's own table, which the host reads its puzzle from too.
        if (System.Environment.GetEnvironmentVariable("M600_ASSETS") is not { Length: > 0 } assets) return null;
        try
        {
            var table = SeedTable.Load(Path.Combine(assets, "seed_atlas.json"));
            _model = new SolveRail(table.Atlas, this);
            _page = new SolveOrbit(table, this, ShellAdapters.Strip.Name);
        }
        catch (Exception error)
        {
            GD.PushError($"the orbit rail has no table of the orbits: {error.Message}");
            return null;
        }
        _page.Changed += () => { if (Shows(_view)) _view!.Refresh(); };
        _rail = new OrbitRail(_model, () => frame.Tokens) { Opened = orbit => Page(frame, orbit) };
        _rail.OrderChanged += ShellAdapters.Macros.Redraw;
        frame.SetContent(OrbitMap.Pane, _map = new OrbitMapPane(_rail, frame, orbit => Open(frame, orbit)));
        return _rail;
    }

    public IReadOnlyList<int>? Order => _rail?.Cells().Select(cell => cell.Orbit).ToArray();

    // K2 gap package 8a: a press on the map of the orbits. Its question and the page stand on the rail.
    private void Open(ChromeFrame frame, int orbit)
    {
        if (_seat is null) frame.Say(SessionRows.NoSession, true);
        else OnRail(SolveRail.SwitchRow, () => _rail?.Open(orbit));
    }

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
            var view = _view = new OrbitPageView(page, () => frame.Tokens, text => { DisplayServer.ClipboardSet(text); frame.Say("Copied"); });
            // The rail puts it in after this call.
            Callable.From(() => { if (Shows(view)) view.TakeKeyboard(frame); }).CallDeferred();
        }
        return _view;
    }

    public bool Escape()
    {
        if (_seat is not { } seat || _rail is not { Expanded: not null } rail || !Shows(_view) || !_view!.HasEscape(seat.Frame)) return false;
        rail.Expand(null);
        return true;
    }

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model || _rail is not { } rail || _page is not { } page)
        {
            return;
        }
        _seat = seat;
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Feed.Received += page.Take;
        seat.Feed.Closed += page.Close;
        seat.Frame.Rebuilt += rail.Refresh;
        seat.Frame.Recoloured += rail.Refresh;
        ShellAdapters.Lifecycle.ModeChanged += OnModeChanged;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Happened += happened =>
        {
            foreach (var one in happened)
                if (one is { Kind: SolveKind.OrbitFinished, Orbit: { } orbit })
                    _model?.Done(one.Of, orbit);
        });
        if (seat.Feed.Last is { } last)
        {
            model.Take(last);
            page.Take(last);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat && _model is { } model && _rail is { } rail && _page is { } page)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Feed.Received -= page.Take;
            seat.Feed.Closed -= page.Close;
            seat.Frame.Rebuilt -= rail.Refresh;
            seat.Frame.Recoloured -= rail.Refresh;
            ShellAdapters.Lifecycle.ModeChanged -= OnModeChanged;
        }
        _model?.Close();
        _page?.Close();
        (_seat, _model, _rail, _map, _page, _view, _picked, _clicked) = (null, null, null, null, null, null, default, null);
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
        // The page's list comes after the rail's own numbers.
        var first = _model?.Due == true;
        _model?.Step(_map?.IsVisibleInTree() == true || _rail?.IsVisibleInTree() == true, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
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
        || command == SolveStrip.TargetRow && argument == null && Listed);

    public string? Unavailable(string command, string? argument) => command == SolveStrip.TargetRow ? null : _model is not { } model ? SessionRows.NoSession : !model.Locks ? SolveRail.JumbleOff
        : SolveRail.Named(argument) is null ? BlockKeys.BadOrbit : null;

    /// <summary>A typed row, for the orbit that it names: the question stands on the rail, as after a press there.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == SolveStrip.TargetRow) _page?.Target();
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
}
