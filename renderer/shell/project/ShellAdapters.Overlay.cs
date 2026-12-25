using System;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2's packages C1 and C2, the solver's overlay over the product: layouts, keymap and theme. The host's exports are
/// declared in HostLibrary.Overlay.cs, and every decision is <see cref="OverlaySession"/>'s; the adapter only joins it to
/// the frame.
/// </summary>
internal interface IOverlayAdapter : IShellAdapter
{
    /// <summary>The customisations of this window. They are out of use until <see cref="Open"/>: a window without the frame
    /// and sample mode never open them.</summary>
    OverlaySession Session { get; }

    /// <summary>Reads the solver's file before a session opens, or in safe mode has the host leave it alone.</summary>
    void Open(HostLibrary library, IntPtr host, bool safeMode);

    /// <summary>The parts of the window that a customisation goes to and that no seat has. ShellChrome gives them while it
    /// makes the frame.</summary>
    void Bind(OverlayChrome chrome);
}

/// <summary>The appearance's panel, the change of every reader of the keys, the layout history, and the session's keys and
/// receipts, which a commit settles and reads.</summary>
internal sealed record OverlayChrome(AppearancePanel Appearance, Action<Keymap> TakeKeys, LayoutTracker Tracker, Action SettleKeys, Action TakeReceipts);

internal static partial class ShellAdapters
{
    public static IOverlayAdapter Overlay { get; } = new OverlayAdapter();
}

internal sealed class OverlayAdapter : IOverlayAdapter, IOverlayWindow
{
    private AdapterSeat? _seat;
    private OverlayChrome? _chrome;

    public OverlaySession Session { get; private set; } = new(null);
    public string? Missing => Session.Missing;

    public void Open(HostLibrary library, IntPtr host, bool safeMode)
    {
        Session = new OverlaySession(new NativeHost(library, host));
        Session.Open(OverlaySession.ResolveFolder(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable), OS.GetUserDataDir()), safeMode);
    }

    public void Bind(OverlayChrome chrome) => _chrome = chrome;

    public void Attach(AdapterSeat seat)
    {
        if (_chrome is null)
        {
            return;
        }
        _seat = seat;
        seat.Feed.Received += Session.Received;
        Session.Attach(this);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Session.Received;
        }
        Session.Detach();
        _seat = null;
        _chrome = null;
    }

    public bool Handles(string command, string? argument) => Session.Handles(command, argument);
    public string? Unavailable(string command, string? argument) => Session.Unavailable(command, argument);
    public void Execute(string command, string? argument, UserEvent? asked) => Session.Execute(command, argument, asked);

    // The window, while it is attached.
    private ChromeFrame Frame => _seat!.Frame;
    string IOverlayWindow.Layout => Frame.Workspace;
    WorkspaceSet IOverlayWindow.Layouts => Frame.Workspaces;
    FrameModel IOverlayWindow.Model => Frame.Model;
    LayoutKeeps? IOverlayWindow.Keeps => Frame.Keeps;
    LayoutPreviews? IOverlayWindow.Previews => Frame.Previews;
    Appearance IOverlayWindow.Look => _chrome!.Appearance.Look;
    LayoutTracker IOverlayWindow.Tracker => _chrome!.Tracker;
    SessionFeed IOverlayWindow.Feed => _seat!.Feed;
    bool IOverlayWindow.Warned => Frame is { Message: not null, MessageWarns: true };
    void IOverlayWindow.TakeLayouts(WorkspaceSet layouts, string? show) => Frame.TakeWorkspaces(layouts, show);
    void IOverlayWindow.TakeKeys(Keymap keys) => _chrome!.TakeKeys(keys);
    void IOverlayWindow.TakeLook(string stored) => _chrome!.Appearance.Edit(a => a.Restore(stored), true, true);
    void IOverlayWindow.SettleKeys() => _chrome!.SettleKeys();
    void IOverlayWindow.TakeReceipts() => _chrome!.TakeReceipts();
    SentCall IOverlayWindow.Send(string row, string args, UserEvent? asked) => _seat!.Send(row, args, asked);
    void IOverlayWindow.Say(string text, bool warns) => Frame.Say(text, warns);
    void IOverlayWindow.Unsay() => Frame.Unsay(LayoutPreviews.IsApplied);

    private sealed class NativeHost(HostLibrary library, IntPtr host) : IOverlayHost
    {
        public string? MissingExport => library.MissingOverlayExport();
        public int Open(string folder, bool safeMode) => library.OverlayOpen(host, folder, safeMode);
        public int State() => library.OverlayState(host);
        public int Lay(string product) => library.OverlayLay(host, product);
        public int Preview(string request, out ulong id) => library.OverlayPreview(host, request, out id);
        public int Commit(ulong id) => library.OverlayCommit(host, id);
        public string Answer() => library.Answer(host);
        public string LastError() => library.LastError(host);
    }
}
