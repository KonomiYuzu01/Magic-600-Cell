using System;
using System.Runtime.InteropServices;

namespace Magic600.Shell;

/// <summary>What the platform knows of the keyboard before the window has the focus. Godot knows only the keys that were
/// pressed since its window came up, so the keys held at the start are read from the system.</summary>
internal static class PlatformKeys
{
    private const int VkShift = 0x10;

    /// <summary>Whether Shift is down now, or null where that cannot be read: the program then starts as it always does.</summary>
    public static bool? ShiftHeld()
    {
        if (!OperatingSystem.IsWindows())
        {
            return null;
        }
        try
        {
            return (GetAsyncKeyState(VkShift) & 0x8000) != 0;
        }
        catch (Exception failure) when (failure is DllNotFoundException or EntryPointNotFoundException)
        {
            return null;
        }
    }

    [DllImport("user32.dll")]
    private static extern short GetAsyncKeyState(int key);
}
