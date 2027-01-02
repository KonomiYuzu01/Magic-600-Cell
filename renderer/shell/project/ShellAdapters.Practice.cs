using System;
using System.Collections.Generic;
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
/// Local: a button that runs session.practice with everything, a small one for the sheet that leaves something out
/// (<see cref="TakeAlongSheet"/>), and one for the last copy where one is there. While the copy is open, the line of what came along and
/// its list (<see cref="CameAlongSheet"/>) stand in their place. In a copy the band above the views says what it is.</summary>
internal sealed class PracticeAdapter : IPracticeAdapter, ICopyHost
{
    private const string ButtonName = "PracticeCopy", ChooseName = "PracticeCopyChoose", AgainName = "PracticeCopyAgain", LineName = "PracticeCopyAlong", ListName = "PracticeCopyList";
    // One for the program: a copy that runs is not forgotten when the frame or the host is another one.
    private readonly PracticeWindow _window;
    private AdapterSeat? _seat;
    private (string? Line, string? Again, string? Why, CameAlong? Along)? _shown;
    private TakeAlongSheet? _choice;
    private CameAlongSheet? _list;
    // The solve that the sheet was opened for, and what came along as it was said last.
    private string? _for;
    private CameAlong? _said;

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
        _choice = new TakeAlongSheet(() => seat.Frame.Tokens);
        _choice.Asked += Makes;
        _list = new CameAlongSheet(() => seat.Frame.Tokens);
        seat.Frame.Overlays.AddChild(_choice);
        seat.Frame.Overlays.AddChild(_list);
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
        (_window.Host, _window.Says, _window.Tells, _seat, _choice, _list, _for) = (null, _ => { }, (_, _, _) => { }, null, null, null, null);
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
        if (line == PracticeWindow.TryWords && D02.ShellLocal.Plan.Jumble && D02.ShellJumble.Host?.Naming.Named == null) line = null;
        var why = line is not null ? seat.Why(SessionLifecycle.Practice, null) : null;
        var open = ShellAdapters.Lifecycle.Open;
        var again = line is null ? null : _window.Back(open, PracticeWindow.Own);
        var along = line is null ? null : _window.Along(open, PracticeWindow.Own);
        // The sheet is about one solve, and goes where no copy of it can be made now.
        if (_choice is { IsOpen: true } choice && (line != PracticeWindow.TryWords || open.Folder != _for)) choice.Close();
        if (_list is { IsOpen: true } list && !ReferenceEquals(list.Shown, along)) list.Close();
        if (_shown == (line, again, why, along)) return;
        _shown = (line, again, why, along);
        Way(seat, ButtonName, line, why, () => Runs(null));
        Way(seat, ChooseName, line == PracticeWindow.TryWords ? TakeAlong.Title : null, why, Chooses, true);
        Way(seat, LineName, along?.Line, null, Lists);
        Way(seat, ListName, along is null ? null : CameAlong.Title, null, Lists, true);
        Way(seat, AgainName, again, why, () => Runs(SessionLifecycle.AgainArgument));
        if (along is null || ReferenceEquals(along, _said)) return;
        _said = along;
        // Where Local does not show its lines, the window says it once.
        if (!seat.Frame.Local.Readouts.IsVisibleInTree()) seat.Frame.Say(along.Line);
    }

    private void Runs(string? argument) => _seat?.Run(SessionLifecycle.Practice, argument, UserEvent.Click("practice line"));

    private void Chooses()
    {
        _for = ShellAdapters.Lifecycle.Open.Folder;
        _choice?.Open();
    }

    // The sheet's own press: a copy with just these switches. Where none is made, the sheet stays as it is and says why.
    private void Makes(IReadOnlyList<string> left)
    {
        if (_seat is not { } seat || _choice is not { } sheet) return;
        var argument = TakeAlong.Argument(left);
        var why = seat.Why(SessionLifecycle.Practice, argument);
        if (why is null)
        {
            seat.Run(SessionLifecycle.Practice, argument, UserEvent.Click("practice sheet"));
            if (_window.Stands) { sheet.Close(); return; }
            why = _window.Refusal ?? SessionRows.OtherSession;
        }
        sheet.Tell(SessionLifecycle.Plain(why));
    }

    private void Lists()
    {
        if (_window.Along(ShellAdapters.Lifecycle.Open, PracticeWindow.Own) is { } along) _list?.Show(along);
    }

    // One of the lines: a button with these words. Without words it is not there.
    private static void Way(AdapterSeat seat, string name, string? words, string? why, Action press, bool small = false)
    {
        var readouts = seat.Frame.Local.Readouts;
        var button = readouts.GetNodeOrNull<Button>(name);
        if (button is null)
        {
            // All of them are made at once, so that they always stand in one order.
            button = ChromeWidgets.Tool("", "");
            (button.Name, button.AutowrapMode, button.Alignment, button.FocusMode) = (name, TextServer.AutowrapMode.WordSmart, HorizontalAlignment.Left, Control.FocusModeEnum.All);
            if (small) button.ThemeTypeVariation = ControlSlots.SmallKey;
            button.Pressed += press;
            readouts.AddChild(button);
        }
        // The keyboard stays at the line where the button that had it goes.
        if (words is null && button.HasFocus()) readouts.GetNodeOrNull<Button>(ButtonName)?.GrabFocus();
        (button.Visible, button.Text, button.Disabled, button.TooltipText) = (words is not null, words ?? "", why is not null, why ?? "");
    }

    (ulong Job, string? Why) ICopyHost.Begin(string request) =>
        _seat is not { Library: { } library } seat ? (0, SessionRows.NoSession)
        : library.LifecycleStart(seat.Host, request, out var job) == HostLibrary.Ok ? (job, job == 0 ? PracticeWindow.Unlike : null) : (0, library.LastError(seat.Host));

    (string? Folder, string? Why, CameAlong? Things) ICopyHost.Take(ulong job)
    {
        if (_seat is not { Library: { } library } seat) return (null, SessionRows.NoSession, null);
        if (library.LifecycleTake(seat.Host, job) == HostLibrary.Ok)
        {
            var answer = library.Answer(seat.Host);
            return PracticeWindow.Made(answer) is { } folder ? (folder, null, PracticeWindow.Things(answer)) : (null, PracticeWindow.Unlike, null);
        }
        var why = library.LastError(seat.Host);
        return (null, why.StartsWith(ServiceAnswers.Busy, StringComparison.Ordinal) ? null : why, null);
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
