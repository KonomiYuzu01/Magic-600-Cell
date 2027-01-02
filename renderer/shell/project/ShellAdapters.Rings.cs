using System;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters { public static RingsAdapter Rings { get; } = new(); }

/// <summary>
/// Package P10 (P10.21–P10.23, P10.25): mounts six 4D rotation rings and four axis alignment controls in
/// <see cref="ChromeFrame.RoundView"/> round Global and Local. Each turns what its picture is drawn with
/// (<see cref="D02.ShellCamera.Q"/> or <see cref="D02.ShellCamera.Spin"/>) and sets <see cref="D02.ShellCamera.Dirty"/>; holds no rotation of its own and makes zero per-frame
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
        _globalRings = Turning(() => D02.ShellJumble.Camera, GlobalStill);
        _localRings = Turning(() => D02.ShellLocal.Camera(D02.ShellJumble.Camera), throughW => throughW ? LocalKeepsW : null);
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

    private const string LocalKeepsW = "Local keeps its cap before the eye, so it does not turn through w",
        RingsHaveNoW = "The Hopf rings are laid out in x, y and z: choose the projection chain to turn through w",
        SheetLiesFlat = "The ring sheet lies flat and does not turn";

    private static string? GlobalStill(bool throughW) => D02.ShellHopf.Drawn == D02.ShellHopf.Sheet ? SheetLiesFlat
        : throughW && D02.ShellHopf.Drawn != D02.ShellHopf.Chain ? RingsHaveNoW : null;

    // A ring turns what stands in the picture, as the hand sees it, and keeps no turning of its own. The projection chain draws the 4D
    // turning under the spin, so there the ring turns Q beneath it; every other picture is drawn with the spin alone.
    private static ViewRings Turning(Func<D02.ShellCamera> camera, Func<bool, string?> still)
    {
        double[] seen = new double[16];
        double[] Read()
        {
            var now = camera();
            if (still(true) == null) now.Chain().CopyTo(seen, 0);
            else for (int i = 0; i < 16; i++) seen[i] = now.Spin[i % 4 * 4 + i / 4];
            return seen;
        }
        void Write()
        {
            var now = camera();
            for (int row = 0; row < 4; row++)
                for (int column = 0; column < 4; column++)
                {
                    double sum = 0;
                    if (still(true) == null) for (int k = 0; k < 4; k++) sum += now.Spin[row * 4 + k] * seen[k * 4 + column];
                    if (still(true) == null) now.Q[row * 4 + column] = sum;
                    else now.Spin[row * 4 + column] = seen[column * 4 + row];
                }
            now.Dirty = true;
        }
        return new ViewRings(Read, Write, still);
    }

    // Zero per-frame host asks: Shell sends m6h_set_camera only when ShellCamera.Dirty is true. Another picture has other rings that turn it.
    public void Step(ulong adopted)
    {
        if (_drawn == D02.ShellHopf.Drawn) return;
        _drawn = D02.ShellHopf.Drawn; _globalView?.Dress();
    }
    private uint? _drawn;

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
