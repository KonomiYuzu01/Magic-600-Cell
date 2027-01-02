using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters { public static RingsAdapter Rings { get; } = new(); }

/// <summary>
/// Package P10 (P10.21–P10.23, P10.25): mounts six 4D rotation rings and four axis alignment controls in
/// <see cref="ChromeFrame.RoundView"/> round Global and Local. Reads and writes live <see cref="D02.ShellCamera.Q"/>
/// directly and sets <see cref="D02.ShellCamera.Dirty"/>; holds no rotation of its own and makes zero per-frame
/// host calls.
/// </summary>
internal sealed class RingsAdapter : IShellAdapter
{
    private AdapterSeat? _seat;
    private ViewRings? _globalRings, _localRings;
    private ViewRingsView? _globalView, _localView;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return;
        _seat = seat;
        _globalRings = new ViewRings(
            () => D02.ShellJumble.Camera.Q,
            () => D02.ShellJumble.Camera.Dirty = true);
        _localRings = new ViewRings(
            () => D02.ShellLocal.Camera(D02.ShellJumble.Camera).Q,
            () => D02.ShellLocal.Camera(D02.ShellJumble.Camera).Dirty = true);
        _globalView = new ViewRingsView(_globalRings, "Global", () => seat.Frame.Tokens, StripWidth);
        _localView = new ViewRingsView(_localRings, "Local", () => seat.Frame.Tokens, StripWidth);
        Mount(seat.Frame);
        seat.Frame.OnLook(OnLook);
    }

    public void Detach()
    {
        if (_seat is { } seat && GodotObject.IsInstanceValid(seat.Frame))
        {
            seat.Frame.OffLook(OnLook);
            seat.Frame.RoundView(Parts.Global, null);
            seat.Frame.RoundView(Parts.Local, null);
        }
        if (_globalView != null && GodotObject.IsInstanceValid(_globalView)) _globalView.QueueFree();
        if (_localView != null && GodotObject.IsInstanceValid(_localView)) _localView.QueueFree();
        (_seat, _globalRings, _localRings, _globalView, _localView) = (null, null, null, null, null);
    }

    public void LetGo()
    {
        _globalView?.LetGo();
        _localView?.LetGo();
    }

    // Zero per-frame host asks: Shell sends m6h_set_camera only when ShellCamera.Dirty is true.
    public void Step(ulong adopted) { }

    private int StripWidth() => _seat is { } seat && GodotObject.IsInstanceValid(seat.Frame)
        ? seat.Frame.Tokens.Px("bar.height") : 0;

    private void Mount(ChromeFrame frame)
    {
        int width = StripWidth();
        frame.RoundView(Parts.Global, _globalView, width);
        frame.RoundView(Parts.Local, _localView, width);
    }

    private void OnLook()
    {
        if (_seat is not { } seat || !GodotObject.IsInstanceValid(seat.Frame)) return;
        Mount(seat.Frame);
        _globalView?.Dress();
        _localView?.Dress();
    }
}
