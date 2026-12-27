using System;
using System.Globalization;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package V1: what the solver's own programs draw. The host's exports are declared in HostLibrary.Views.cs,
/// the panel's rules are in <see cref="OwnView"/>.</summary>
internal interface IViewsAdapter : IShellAdapter
{
}

internal static partial class ShellAdapters
{
    public static IViewsAdapter Views { get; } = new ViewsAdapter();
}

/// <summary>Script panel 1 shows the drawing. Each frame asks the host for one number, and only another number is read
/// further (<see cref="OwnView.Follow"/>): no frame waits for a program or its layout, which the host makes on the run's own
/// thread.</summary>
internal sealed class ViewsAdapter : IViewsAdapter
{
    private const string Panel = "slot.1";
    private readonly OwnView _view = new();
    private readonly PuzzleMarksOverlay _marks = new();
    private AdapterSeat? _seat;
    private D02.ShellOwnView? _panel;
    private Asked? _host;
    // The mark whose details are on the panel.
    private (ulong Generation, int Mark) _picked = (0, -1);

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero)
        {
            return;
        }
        _seat = seat;
        _host = new Asked(seat.Library, seat.Host);
        _marks.Attach(seat);
        _panel = new D02.ShellOwnView(_view, () => seat.Frame.Tokens, Run, Stop, ToggleMarks, () => _marks.Hidden);
        seat.Frame.SetContent(Panel, _panel);
        seat.Frame.Recoloured += _panel.Refresh;
    }

    public void Detach()
    {
        _marks.Detach(_seat);
        _view.Forget();
        if (_seat is { } seat && _panel is { } panel)
        {
            seat.Frame.Recoloured -= panel.Refresh;
        }
        (_seat, _panel, _host, _picked) = (null, null, null, (0, -1));
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { Library: { } library } seat || _panel is not { } panel || _host is not { } host)
        {
            return;
        }
        if (_view.Follow(host))
        {
            panel.Refresh();
        }
        Pick(library, seat, panel);
        _marks.Step(seat, _view, adopted);
    }

    private void ToggleMarks()
    {
        _marks.ToggleHidden();
        _panel?.Refresh();
    }

    // The details follow the focus. While keys hold the session the host cannot say them, and the next frame asks again.
    private void Pick(HostLibrary library, AdapterSeat seat, D02.ShellOwnView panel)
    {
        var at = (_view.Drawing?.Generation ?? 0, _view.Focus);
        if (at == _picked)
        {
            return;
        }
        if (at.Focus < 0)
        {
            panel.Details = Array.Empty<string>();
        }
        else
        {
            var code = library.OwnViewPick(seat.Host, at.Item1, (uint)_view.Drawing!.Marks[at.Focus].Row);
            if (code == HostLibrary.Unavailable)
            {
                panel.Details = Array.Empty<string>();
                return;
            }
            panel.Details = code == HostLibrary.Ok ? _view.Details(library.Answer(seat.Host)) : new[] { library.LastError(seat.Host) };
        }
        _picked = at;
    }

    // Runs the program that drew once more, with the marked rows or without: the solver pressed the panel's button. What it
    // runs is OwnView.Again, asked of the host as it is after the keys on their way. The rows are given directly before the
    // run, and forgotten when no run came of it.
    private void Run(bool marked)
    {
        if (_seat is not { Library: { } library } seat || _panel is not { } panel || _host is not { } host)
        {
            return;
        }
        if (seat.Prepare() is { } busy)
        {
            seat.Frame.Say(busy, true);
            return;
        }
        if (_view.Follow(host))
        {
            panel.Refresh();
        }
        if (_view.Again is not { } row)
        {
            return;
        }
        if (((marked ? _view.NoInput : null) ?? ShellAdapters.Services.Held()) is { } no)
        {
            seat.Frame.Say(RowWords.Plain(no), true);
            return;
        }
        var generation = _view.Drawing?.Generation ?? 0;
        if (library.OwnViewInput(seat.Host, generation, marked ? _view.Marked.Select(one => (uint)one).ToArray() : Array.Empty<uint>()) != HostLibrary.Ok)
        {
            seat.Frame.Say(RowWords.Plain(library.LastError(seat.Host)), true);
            return;
        }
        var sent = seat.Send(row, "{}", UserEvent.Click("own view"));
        if (sent.State != SentState.Running)
        {
            library.OwnViewInput(seat.Host, generation, Array.Empty<uint>());
        }
        if (sent.State == SentState.NotSent)
        {
            seat.Frame.Say(RowWords.Plain(sent.Why ?? SessionRows.NoSession), true);
        }
    }

    private void Stop()
    {
        if (_seat is { } seat && _view.Busy && seat.Feed.Jobs.Named(_view.Run!.Job.ToString(CultureInfo.InvariantCulture)) is { } job)
        {
            seat.Feed.Jobs.Stop(job);
        }
    }

    // The host's answers about the solver's own views, as the panel's rules ask for them.
    private sealed class Asked : IOwnViewHost
    {
        private readonly HostLibrary _library;
        private readonly IntPtr _handle;

        public Asked(HostLibrary library, IntPtr handle) => (_library, _handle) = (library, handle);

        public bool Status(ref ulong change) => _library.OwnViewStatus(_handle, ref change) == HostLibrary.Ok;

        public (string? Answer, bool Later) Read()
        {
            var code = _library.OwnViewRead(_handle);
            return (code == HostLibrary.Ok ? _library.Answer(_handle) : null, code == HostLibrary.Unavailable);
        }

        public string? Drawing(ulong generation) =>
            _library.OwnViewDrawing(_handle, generation) == HostLibrary.Ok ? _library.Answer(_handle) : null;
    }
}
