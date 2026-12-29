using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

// K2 unit signals: fixed opaque 1280x720 window across DPI scales, `previews`/`ready.json`, sibling `files`, quiet external close.
public partial class Shell
{
    private UnitSignals? _unit;
    private bool _unitClose, _unitFrameSubmitted, _unitUnsaved;
    private long _unitCloseWaitStart;
    private ulong _deviceEpoch, _unitOpenRevision;
    private UnitBackdrop? _unitBackdrop;

    private bool TakeUnitExternalClose() => _unit?.TakeExternalClose() == true;

    private void InitUnit()
    {
        if ((_unit = UnitSignals.TryOpen(System.Environment.GetEnvironmentVariable)) is null) return;
        AddChild(_unitBackdrop = new UnitBackdrop());
        MoveChild(_unitBackdrop, 0);
        LockUnitWindow();
        if (_unit.SiblingFiles is not { } files) return;
        SessionServices.StartFolder = files;
        if (UnitSignals.DialogFolderFile(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable)) is not { } keep) return;
        try
        {
            if (Path.GetDirectoryName(keep) is { Length: > 0 } dir) Directory.CreateDirectory(dir);
            File.WriteAllText(keep, files);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
    }

    private void AttachUnitModule(IntPtr window) { if (_unit is not null) _modules.Add(new UnitWindowModule(this, window)); }

    private void StepUnitWindow()
    {
        if (_unit is null) return;
        var mode = DisplayServer.WindowGetMode();
        var size = DisplayServer.WindowGetSize();
        if (UnitSignals.NeedsWindowRelock(mode == DisplayServer.WindowMode.Minimized, mode == DisplayServer.WindowMode.Windowed, size.X, size.Y)) LockUnitWindow();
        _unitBackdrop?.Update(_unitFrameSubmitted && _host != IntPtr.Zero ? _area : default, _chrome?.Frame.Tokens.C("window.background"));
    }

    private void NoteUnitFrame(HostLibrary.Submitted frame)
    {
        if (_unit is null) return;
        if (_openRevision != _unitOpenRevision) { _unitOpenRevision = _openRevision; _unit.ResetSession(); }
        if (frame.Held == 0) _unitFrameSubmitted = true;
        bool hasAfter = !previewWaits && panedPreview.Any(p => p.View == "Preview after");
        ulong? whole = frame.Held == 0 && frame.Panes > 0 && hasAfter ? repairPreview?.WholePreview(frame.EngineRevision) : null;
        _unit.RecordPreview(new UnitFrame(true, frame.Held != 0, (int)frame.Panes, hasAfter, frame.EngineRevision, whole));
    }

    private void NoteUnitReady(HostLibrary library)
    {
        if (_unit is null || _unit.ReadyWritten || _firstShown is null || _closeBegun || !_attached || _chrome is null || !_session || !Drawn || KeysWaiting
            || ShellAdapters.Lifecycle.Unread is not null || Engine.GetFramesDrawn() == 0) return;
        string? session = ShellAdapters.Lifecycle.Open.Session ?? _chrome.Feed.Last?.Session;
        string? services = library.Services(_host) == HostLibrary.Ok ? library.Answer(_host) : null;
        _unit.TryWriteReady(new UnitReadyState(_session, session, true, _deviceEpoch, true,
            ShellChrome.SampleOn || D02.ShellJumble.Watched, System.Environment.GetEnvironmentVariable("M600_BUILD_IDENTITY"), services));
    }

    private bool PrepareUnitClose()
    {
        if (!_unitClose) { FinishUnitLeave(); return true; }
        _chrome?.Frame.OpenOverlay?.Close();
        ((ISessionHost)this).Read();
        if (_chrome is { } chrome)
        {
            foreach (var job in chrome.Feed.Jobs.Live.Where(j => !UnitSignals.MustWaitOnClose(j)).ToArray()) ((ISessionHost)this).Cancel(job);
            if (chrome.Feed.Jobs.Live.Any(UnitSignals.MustWaitOnClose))
            {
                if (_unitCloseWaitStart == 0) _unitCloseWaitStart = Stopwatch.GetTimestamp();
                if (Stopwatch.GetElapsedTime(_unitCloseWaitStart).TotalSeconds < UnitSignals.CloseJobWaitSeconds)
                {
                    GetTree().CreateTimer(0.1).Timeout += BeginClose;
                    return false;
                }
            }
        }
        _unitCloseWaitStart = 0;
        SessionServices.UnitClose = true;
        SessionServices.UnitSaveUnsaved = _unit is { } u ? u.SaveUnsaved : null;
        SessionServices.UnitUnsaved = false;
        return true;
    }

    private void FinishUnitLeave()
    {
        _unitUnsaved |= SessionServices.UnitUnsaved;
        if (_unitUnsaved) SessionLifecycle.UnitUnsaved = true;
        SessionServices.UnitClose = false;
        SessionServices.UnitSaveUnsaved = null;
        SessionServices.UnitUnsaved = false;
    }

    private void NoteUnitCloseResult(bool stays, string error)
    {
        if (!UnitSignals.CloseRefused(stays, error)) return;
        if (!_unitUnsaved && _unit is { } u) foreach (var doc in ShellAdapters.Services.Set.Documents.Where(d => d.Dirty)) u.SaveUnsaved(doc.Text);
        _unitUnsaved = SessionLifecycle.UnitUnsaved = true;
    }

    private void CloseUnit() { _unit?.Dispose(); _unit = null; _unitClose = _unitUnsaved = false; _unitCloseWaitStart = 0; SessionServices.StartFolder = null; SessionLifecycle.UnitUnsaved = false; FinishUnitLeave(); }

    private static void LockUnitWindow()
    {
        var size = new Vector2I(UnitSignals.Width, UnitSignals.Height);
        DisplayServer.WindowSetMode(DisplayServer.WindowMode.Windowed);
        DisplayServer.WindowSetFlag(DisplayServer.WindowFlags.ResizeDisabled, true);
        DisplayServer.WindowSetMinSize(size); DisplayServer.WindowSetMaxSize(size); DisplayServer.WindowSetSize(size);
        if (!OperatingSystem.IsWindows()) return;
        var hwnd = (IntPtr)DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle);
        if (hwnd == IntPtr.Zero) return;
        UnitWin32.SetWindowLongPtrW(hwnd, -16, (IntPtr)UnitSignals.StripResizeStyles(UnitWin32.GetWindowLongPtrW(hwnd, -16).ToInt64()));
        var (w, h) = UnitWin32.OuterSize(hwnd, UnitWin32.GetDpiForWindow(hwnd));
        UnitWin32.SetWindowPos(hwnd, IntPtr.Zero, 0, 0, w, h, 0x36); // SWP_NOMOVE|NOZORDER|NOACTIVATE|FRAMECHANGED
    }

    private sealed partial class UnitBackdrop : Control
    {
        private Rect2I _cut;
        private Color? _colour;
        public UnitBackdrop() { Name = "UnitBackdrop"; MouseFilter = MouseFilterEnum.Ignore; SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }
        public void Update(Rect2I cut, Color? c) { if (cut != _cut || c != _colour) { (_cut, _colour) = (cut, c); QueueRedraw(); } }
        public override void _Draw()
        {
            if (_colour is not { } c) return;
            c.A = 1f;
            var all = new PaneRect(0, 0, (int)Math.Ceiling(Size.X), (int)Math.Ceiling(Size.Y));
            var holes = _cut.Size.X > 0 && _cut.Size.Y > 0 ? new[] { new PaneRect(_cut.Position.X, _cut.Position.Y, _cut.Size.X, _cut.Size.Y) } : Array.Empty<PaneRect>();
            foreach (PaneRect p in ViewPanes.Ground(all, holes)) DrawRect(new Rect2(p.X, p.Y, p.Width, p.Height), c);
        }
    }

    private sealed unsafe class UnitWindowModule(Shell shell, IntPtr hwnd) : IShellModule
    {
        public bool OnWindowMessage(uint msg, nuint wParam, nint lParam, long qpc)
        {
            if (msg is 0x0010 or 0x0112) return shell._unit?.OnWindowMessage(msg, wParam) == true;
            if (msg == 0x0024) { var (w, h) = UnitWin32.OuterSize(hwnd, UnitWin32.GetDpiForWindow(hwnd)); var m = (UnitWin32.MinMaxInfo*)lParam; m->MinX = m->MaxX = w; m->MinY = m->MaxY = h; return true; }
            if (msg == 0x0046) { var p = (UnitWin32.WindowPos*)lParam; if ((p->Flags & 1) == 0 && !UnitWin32.IsIconic(hwnd)) (p->Cx, p->Cy) = UnitWin32.OuterSize(hwnd, UnitWin32.GetDpiForWindow(hwnd)); return false; }
            if (msg == 0x02E0) { uint d = (uint)(wParam & 0xFFFF); var (w, h) = UnitWin32.OuterSize(hwnd, d == 0 ? 96u : d); var r = (UnitWin32.Rect*)lParam; UnitWin32.SetWindowPos(hwnd, IntPtr.Zero, r->Left, r->Top, w, h, 0x14); return true; }
            return false;
        }
        public void OnFrame(HostLibrary.Submitted frame, long qpc) { }
        public void OnPresented(HostLibrary.Presented row) { }
        public void Dispose() { }
    }

    private static class UnitWin32
    {
        [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
        [StructLayout(LayoutKind.Sequential)] public struct MinMaxInfo { public int Rx, Ry, Mx, My, Px, Py, MinX, MinY, MaxX, MaxY; }
        [StructLayout(LayoutKind.Sequential)] public struct WindowPos { public IntPtr Hwnd, After; public int X, Y, Cx, Cy; public uint Flags; }
        [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
        [DllImport("user32.dll")] public static extern IntPtr SetWindowLongPtrW(IntPtr h, int i, IntPtr v);
        [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
        [DllImport("user32.dll")] [return: MarshalAs(UnmanagedType.Bool)] public static extern bool IsIconic(IntPtr h);
        [DllImport("user32.dll")] [return: MarshalAs(UnmanagedType.Bool)] public static extern bool AdjustWindowRectExForDpi(ref Rect r, uint s, [MarshalAs(UnmanagedType.Bool)] bool m, uint e, uint d);
        [DllImport("user32.dll")] [return: MarshalAs(UnmanagedType.Bool)] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
        public static (int W, int H) OuterSize(IntPtr h, uint dpi)
        {
            uint s = (uint)UnitSignals.StripResizeStyles(GetWindowLongPtrW(h, -16).ToInt64()), e = (uint)GetWindowLongPtrW(h, -20).ToInt64();
            var r = new Rect { Right = UnitSignals.Width, Bottom = UnitSignals.Height };
            return AdjustWindowRectExForDpi(ref r, s, false, e, dpi == 0 ? 96u : dpi) ? (r.Right - r.Left, r.Bottom - r.Top) : (UnitSignals.Width, UnitSignals.Height);
        }
    }
}
