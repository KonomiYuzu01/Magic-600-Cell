using System;
using System.IO;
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
}

internal static partial class ShellAdapters
{
    public static IRailAdapter Rail { get; } = new RailAdapter();
}

/// <summary>Brings the receipts and at most one reading a frame to <see cref="SolveRail"/> and sends what a press comes to, by
/// the one way to the session (<see cref="SessionGate"/>).</summary>
internal sealed class RailAdapter : IRailAdapter, IRailHost
{
    private const string OutOfSight = "it asks on the orbit rail, which is not in sight";
    private SolveRail? _model;
    private OrbitRail? _rail;
    private AdapterSeat? _seat;

    public string? Missing => null;

    public Control? Part(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps the size of its views, and its words.
        if (!D02.ShellJumble.Solving) return null;
        if (registry.Commands.ContainsKey(StatusPatterns.ProtectionRow)) registry.Relabel(SolveRail.MarkWords);
        // The order of the cells is the model's own table, which the host reads its puzzle from too.
        if (System.Environment.GetEnvironmentVariable("M600_ASSETS") is not { Length: > 0 } assets) return null;
        try
        {
            _model = new SolveRail(OrbitAtlas.Parse(File.ReadAllText(Path.Combine(assets, "seed_atlas.json"))), this);
        }
        catch (Exception error)
        {
            GD.PushError($"the orbit rail has no table of the orbits: {error.Message}");
            return null;
        }
        return _rail = new OrbitRail(_model, () => frame.Tokens);
    }

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model || _rail is not { } rail)
        {
            return;
        }
        _seat = seat;
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Frame.Rebuilt += rail.Refresh;
        seat.Frame.Recoloured += rail.Refresh;
        if (seat.Feed.Last is { } last)
        {
            model.Take(last);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat && _model is { } model && _rail is { } rail)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Frame.Rebuilt -= rail.Refresh;
            seat.Frame.Recoloured -= rail.Refresh;
        }
        _model?.Close();
        (_seat, _model, _rail) = (null, null, null);
    }

    /// <summary>At most one reading, after the frame is submitted, and none while the rail is out of sight, a turn moves or a
    /// key is on its way or waits for its turn.</summary>
    public void Step(ulong adopted)
    {
        if (_seat is { } seat) _model?.Step(_rail?.IsVisibleInTree() == true, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
    }

    public bool Handles(string command, string? argument) => _seat != null && command is SolveRail.SwitchRow or SolveRail.LockRow or SolveRail.UnlockRow;

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession : !model.Locks ? SolveRail.JumbleOff
        : SolveRail.Named(argument) is null ? BlockKeys.BadOrbit : _rail?.IsVisibleInTree() == true ? null : OutOfSight;

    /// <summary>A typed row, for the orbit that it names: the question stands on the rail, as after a press there.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (SolveRail.Named(argument) is not { } orbit) return;
        if (command == SolveRail.SwitchRow) Switch(orbit);
        else _model?.Lock(orbit, command == SolveRail.LockRow);
    }

    public bool Switch(int orbit)
    {
        if (_seat is null || _model is not { } model) return false;
        model.Press(orbit);
        // A question that nobody sees would wait there and act later.
        if (model.Question is not null && _rail?.IsVisibleInTree() != true)
        {
            model.Answer(false);
            Say(SolveRail.SwitchRow, OutOfSight);
        }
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
