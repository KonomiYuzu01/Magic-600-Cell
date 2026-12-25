using System;

namespace Magic600.Shell;

/// <summary>The session a window starts with. <paramref name="Revision"/> is the engine revision it opened at, or 0 for no
/// session; <paramref name="Why"/> is what the solver is told when it did not open, or null.</summary>
internal sealed record OpenedSession(ulong Revision, string? Why = null);

/// <summary>K2's package P2, the session's lifecycle: new, resume, reset, practice and exit. The host's exports are
/// declared in HostLibrary.Lifecycle.cs.</summary>
internal interface ILifecycleAdapter : IShellAdapter
{
    /// <summary>The session at the window's start, before the frame stands. Null leaves the start to the shell, which opens
    /// the session the environment names (M600_SESSION_DIR and M600_TWIST_MENU, as every measured run does), or none.
    /// </summary>
    OpenedSession? Start(HostLibrary library, IntPtr host) => null;

    /// <summary>The window closes: every posted key is answered and the session is still open. Its correctness control, where
    /// a run asks for one, follows on a worker thread.</summary>
    void Closing(HostLibrary library, IntPtr host) { }
}

internal static partial class ShellAdapters
{
    public static ILifecycleAdapter Lifecycle { get; } = new LifecycleAdapter();
}

/// <summary>Not in this build yet: P2 writes it here. After a switch of the session it calls AdapterSeat.Switched.</summary>
internal sealed class LifecycleAdapter : ILifecycleAdapter
{
}
