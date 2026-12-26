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
/// further: no frame waits for a program or its layout, which the host makes on the run's own thread.</summary>
internal sealed class ViewsAdapter : IViewsAdapter
{
    private const string Panel = "slot.1";
    private readonly OwnView _view = new();
    private AdapterSeat? _seat;
    private D02.ShellOwnView? _panel;
    private ulong _change;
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
        _panel = new D02.ShellOwnView(_view, () => seat.Frame.Tokens, Run, Stop);
        seat.Frame.SetContent(Panel, _panel);
        seat.Frame.Recoloured += _panel.Refresh;
    }

    public void Detach()
    {
        _view.Forget();
        if (_seat is { } seat && _panel is { } panel)
        {
            seat.Frame.Recoloured -= panel.Refresh;
        }
        (_seat, _panel, _change, _picked) = (null, null, 0, (0, -1));
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { Library: { } library } seat || _panel is not { } panel)
        {
            return;
        }
        var now = _change;
        if (library.OwnViewStatus(seat.Host, ref now) != HostLibrary.Ok)
        {
            // A host that answers no more: nothing of it is shown as the present.
            Nothing(panel);
            return;
        }
        Pick(library, seat, panel);
        if (now == _change)
        {
            return;
        }
        var code = library.OwnViewRead(seat.Host);
        if (code == HostLibrary.Unavailable)
        {
            // Keys hold the session: the next frame asks again.
            return;
        }
        _change = now;
        if (code != HostLibrary.Ok)
        {
            Nothing(panel);
            return;
        }
        _view.Read(library.Answer(seat.Host), generation =>
            library.OwnViewDrawing(seat.Host, generation) == HostLibrary.Ok ? library.Answer(seat.Host) : null);
        panel.Refresh();
    }

    private void Nothing(D02.ShellOwnView panel)
    {
        if (_view.Drawing != null || _view.Run != null)
        {
            _view.Forget();
            panel.Refresh();
        }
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

    // Runs the program that drew once more, with the marked rows or without: the solver pressed the panel's button. The rows
    // are given directly before the run, and forgotten when no run came of it.
    private void Run(bool marked)
    {
        if (_seat is not { Library: { } library } seat || (_view.Row ?? _view.Run?.Row) is not { } row)
        {
            return;
        }
        if (seat.Prepare() is { } busy)
        {
            seat.Frame.Say(busy, true);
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
}
