using System;
using System.Runtime.InteropServices;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// The window's icon for the title and the taskbar. The engine gives Windows the file's largest picture, squeezed without
/// smoothing; here Windows gets the picture that was drawn for the size it asks for on this screen.
/// </summary>
internal static class WindowIcon
{
    private const uint SetIcon = 0x80;
    private const int Small = 0, Big = 1, SmallWidth = 49, BigWidth = 11;

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr window);

    [DllImport("user32.dll")]
    private static extern int GetSystemMetricsForDpi(int index, uint dpi);

    [DllImport("user32.dll")]
    private static extern IntPtr CreateIconFromResourceEx(byte[] bits, int length, int icon, uint version, int width, int height, uint flags);

    [DllImport("user32.dll")]
    private static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr kind, IntPtr icon);

    /// <summary>Once, when the window is there; the icons live as long as the process. Without a window it does nothing.</summary>
    public static void Show()
    {
        if (OS.GetName() != "Windows") return;
        var window = (IntPtr)DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle);
        if (window == IntPtr.Zero) return;
        var file = FileAccess.GetFileAsBytes((string)ProjectSettings.GetSetting("application/config/windows_native_icon", ""));
        foreach (var (kind, metric) in new[] { (Small, SmallWidth), (Big, BigWidth) })
        {
            var size = GetSystemMetricsForDpi(metric, GetDpiForWindow(window));
            if (IconFile.For(file, size) is not { } picture) return;
            var bits = file[picture];
            var icon = CreateIconFromResourceEx(bits, bits.Length, 1, 0x30000, size, size, 0);
            if (icon != IntPtr.Zero) SendMessageW(window, SetIcon, kind, icon);
        }
    }
}
