using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 gap package 14: the practice copy's window beside this one (<see cref="PracticeWindow"/>). The row that opens it is
/// the lifecycle's (<see cref="SessionLifecycle"/>).</summary>
internal interface IPracticeAdapter : IShellAdapter
{
    /// <summary>The window for copies, or null where none starts: a measured run, sample data, a watched window and a copy.</summary>
    PracticeWindow? For(bool measured);

    /// <summary>This window closes, and asks the copy's to close too.</summary>
    void Leaves();

    /// <summary>Whether the end of this window waits for a copy that still closes (<see cref="PracticeWindow.Holds"/>).</summary>
    bool Holds();
}

internal static partial class ShellAdapters
{
    public static IPracticeAdapter Practice { get; } = new PracticeAdapter();
}

/// <summary>Gives <see cref="PracticeWindow"/> the host's worker and this window's place on the screen, and keeps the one line under
/// Local: a button that runs session.practice, with a second one for the last copy where one is there, or, in a copy, the words that
/// say what it is.</summary>
internal sealed class PracticeAdapter : IPracticeAdapter, ICopyHost
{
    private const string LineName = "PracticeCopyLine", ButtonName = "PracticeCopy", AgainName = "PracticeCopyAgain", CopyTip = "Macros, roles, filters and scripts stay with the solve.";
    // One for the program: a copy that runs is not forgotten when the frame or the host is another one.
    private readonly PracticeWindow _window;
    private AdapterSeat? _seat;
    private ((string Words, bool Runs)? Line, string? Again, string? Why)? _shown;

    public PracticeAdapter() => _window = new(Prepared, start => new CopyProcess(start));

    public string? Missing => null;
    public PracticeWindow? For(bool measured) => measured || D02.ShellJumble.Watched || PracticeWindow.Own ? null : _window;
    public void Leaves() => _window.Leaves();
    public bool Holds() => _window.Holds();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn) return;
        _seat = seat;
        _window.Host = this;
        _window.Says = words => seat.Frame.Say(words, true);
        _window.Tells = (launch, fate, code) => seat.Library?.Evidence(16, (long)launch, (ulong)fate | (ulong)code << 8);
        seat.Frame.Rebuilt += Redress;
        seat.Frame.Recoloured += Redress;
        Redress();
    }

    public void Detach()
    {
        Leaves();
        _window.Goes();
        if (_seat is { } seat)
        {
            seat.Frame.Rebuilt -= Redress;
            seat.Frame.Recoloured -= Redress;
        }
        (_window.Host, _window.Says, _window.Tells, _seat) = (null, _ => { }, (_, _, _) => { }, null);
    }

    public void Step(ulong adopted)
    {
        // The host's answer would wait for a key that is on its way.
        if (_seat?.Waits() == false) _window.Step();
        Dress();
    }

    private void Redress()
    {
        _shown = null;
        Dress();
    }

    private void Dress()
    {
        if (_seat is not { } seat) return;
        var line = PracticeWindow.Own || For(false) is not null ? _window.Line(ShellAdapters.Lifecycle.Open, PracticeWindow.Own) : null;
        if (line is { Words: PracticeWindow.TryWords } && D02.ShellLocal.Plan.Jumble && D02.ShellJumble.Host?.Naming.Named == null) line = null;
        var why = line is { Runs: true } ? seat.Why(SessionLifecycle.Practice, null) : null;
        var again = line is null ? null : _window.Back(ShellAdapters.Lifecycle.Open, PracticeWindow.Own);
        if (_shown == (line, again, why)) return;
        _shown = (line, again, why);
        ViewLine.Set(seat.Frame.Local, LineName, line is { Runs: false } says ? says.Words : null, CopyTip, seat.Frame.Tokens.C("text.dim"));
        Way(seat, ButtonName, null, line is { Runs: true } runs ? runs.Words : null, why);
        Way(seat, AgainName, SessionLifecycle.AgainArgument, again, why);
    }

    // One of the two buttons: it runs session.practice with this argument. Without words it is not there.
    private void Way(AdapterSeat seat, string name, string? argument, string? words, string? why)
    {
        var readouts = seat.Frame.Local.Readouts;
        var button = readouts.GetNodeOrNull<Button>(name);
        if (button is null && words is not null)
        {
            button = ChromeWidgets.Tool("", "");
            (button.Name, button.AutowrapMode, button.Alignment) = (name, TextServer.AutowrapMode.WordSmart, HorizontalAlignment.Left);
            button.Pressed += () => _seat?.Run(SessionLifecycle.Practice, argument, UserEvent.Click("practice line"));
            readouts.AddChild(button);
        }
        if (button is null) return;
        // The keyboard stays at the line where the button that had it goes.
        if (words is null && button.HasFocus()) readouts.GetNodeOrNull<Button>(ButtonName)?.GrabFocus();
        (button.Visible, button.Text, button.Disabled, button.TooltipText) = (words is not null, words ?? "", why is not null, why ?? "");
    }

    (ulong Job, string? Why) ICopyHost.Begin(string request) =>
        _seat is not { Library: { } library } seat ? (0, SessionRows.NoSession)
        : library.LifecycleStart(seat.Host, request, out var job) == HostLibrary.Ok ? (job, job == 0 ? PracticeWindow.Unlike : null) : (0, library.LastError(seat.Host));

    (string? Folder, string? Why) ICopyHost.Take(ulong job)
    {
        if (_seat is not { Library: { } library } seat) return (null, SessionRows.NoSession);
        if (library.LifecycleTake(seat.Host, job) == HostLibrary.Ok) return PracticeWindow.Made(library.Answer(seat.Host)) is { } folder ? (folder, null) : (null, PracticeWindow.Unlike);
        var why = library.LastError(seat.Host);
        return (null, why.StartsWith(ServiceAnswers.Busy, StringComparison.Ordinal) ? null : why);
    }

    private CopyStart Prepared(string folder)
    {
        var window = ((SceneTree)Engine.GetMainLoop()).Root;
        var events = PracticeWindow.Events(System.Environment.GetEnvironmentVariable("M600_EVENTS_DIR") is { Length: > 0 } run ? run : null);
        var at = PracticeWindow.Beside(Place(new(window.Position, window.Size)), Place(DisplayServer.ScreenGetUsableRect(window.CurrentScreen)), window.Position.Y - window.GetPositionWithDecorations().Y,
            System.Environment.GetEnvironmentVariable(UnitSignals.Variable) == "1");
        var arguments = PracticeWindow.Arguments(OS.HasFeature("template") ? null : ProjectSettings.GlobalizePath("res://"), events, at);
        var variables = PracticeWindow.Variables(System.Environment.GetEnvironmentVariables().Keys.Cast<string>(), folder, events, ShellAdapters.Overlay.Session.SafeMode);
        // The record is told of the copy last: its end is told from here on, whatever becomes of its start.
        var evidence = PracticeWindow.NextEvidence();
        if (evidence is { } ev) _seat?.Library?.Evidence(12, (long)ev.Launch);
        return new(OS.GetExecutablePath(), arguments, variables, evidence);
    }

    private static CopyPlace Place(Rect2I of) => new(of.Position.X, of.Position.Y, of.Size.X, of.Size.Y);
}
