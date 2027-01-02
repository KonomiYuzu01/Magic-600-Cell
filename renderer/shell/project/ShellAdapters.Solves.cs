using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 gap package 18: the list of the user's solves (<see cref="SolveFolders"/>), which session.resume shows when it is run
/// without a folder. The row itself is the lifecycle's (<see cref="SessionLifecycle"/>).</summary>
internal interface ISolvesAdapter : IShellAdapter
{
    /// <summary>Opens the list, and has the host look at the solves anew. <paramref name="why"/> stands over them: why the window
    /// shows the list by itself.</summary>
    void Show(string? why = null);

    /// <summary>The folder of a solve by its name in the list, or null.</summary>
    string? Folder(string name);

    /// <summary>What stays of a solve that the list has as damaged, by its name, or null.</summary>
    WholeSteps? Whole(string name);

    /// <summary>Whether the list has read the journal of the solve of this name, and so would know of a damage.</summary>
    bool Reads(string name);
}

internal static partial class ShellAdapters
{
    public static ISolvesAdapter Solves { get; } = new SolvesAdapter();
}

/// <summary>Gives the open list one answer of the host in a frame, and runs session.resume with the name that the solver pressed.</summary>
internal sealed class SolvesAdapter : ISolvesAdapter
{
    // One for the program: a host that is asked again knows each look by its number.
    private readonly SolveFolders _solves = new();
    private AdapterSeat? _seat;
    private SolveListPanel? _panel;

    public string? Missing => null;
    public string? Folder(string name) => _solves.Folder(name);
    public WholeSteps? Whole(string name) => _solves.Whole(name);
    public bool Reads(string name) => _solves.Reads(name);

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn) return;
        _seat = seat;
        _panel = new SolveListPanel(() => seat.Frame.Tokens, _solves, () => ShellAdapters.Lifecycle.Folder);
        _panel.Chosen += name => Resume(seat, name);
        _panel.Other += () => Other(seat);
        seat.Frame.Overlays.AddChild(_panel);
    }

    public void Detach() => (_seat, _panel) = (null, null);

    public void Show(string? why = null)
    {
        _panel?.Show(_seat!.Registry.Commands[SessionLifecycle.Resume].Label);
        if (why != null) _solves.Tell(why);
    }

    public void Step(ulong adopted)
    {
        _solves.Stands(ShellAdapters.Lifecycle.Folder);
        if (_panel is not { IsOpen: true } || _solves.Request is not { } request || _seat is not { Library: { } library } seat) return;
        if (library.SolveList(seat.Host, request) == HostLibrary.Ok) _solves.Take(library.Answer(seat.Host));
        else _solves.Refused(SessionLifecycle.Plain(library.LastError(seat.Host)));
    }

    // The system's dialog. Its answer comes later, when the window may have another host.
    private void Other(AdapterSeat seat)
    {
        FileDialogs.Ask(seat, SessionLifecycle.Resume, new FileQuestion(FileAsk.Folder, "Solve folder"), folders =>
        {
            if (!ReferenceEquals(_seat, seat)) return;
            _panel?.Close();
            Resume(seat, _solves.Pick(folders[0]));
        });
    }

    // The folder stays out of the row: the Console repeats what a row was run with.
    private static void Resume(AdapterSeat seat, string name) => seat.Run(SessionLifecycle.Resume, name, UserEvent.Click("solve list"));
}
