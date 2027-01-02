using System;
using System.Collections.Generic;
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

    /// <summary>Reads the solver's file before a session opens, or in safe mode has the host leave it alone.
    /// <paramref name="follow"/> has the window go over to the solve that the host has open (Shell.FollowSolve).</summary>
    void Open(HostLibrary library, IntPtr host, bool safeMode, Func<bool> follow);

    string? Copy { get; }

    /// <summary>Another solve is open, or a copy of one: the three places say whose settings they change.</summary>
    void Whose();

    /// <summary>The parts of the window that a customisation goes to and that no seat has. ShellChrome gives them while it
    /// makes the frame.</summary>
    void Bind(OverlayChrome chrome);
}

/// <summary>The appearance's panel, the change of every reader of the keys, the layout history, the session's keys and
/// receipts, which a commit settles and reads, the keys in force, the key set in use with its change, and every key set over the
/// keys that the program ships.</summary>
internal sealed record OverlayChrome(AppearancePanel Appearance, Action<Keymap> TakeKeys, LayoutTracker Tracker, Action SettleKeys, Action TakeReceipts,
    Func<Keymap> Keys, Func<string?> KeySet, Action<string> UseKeySet, IReadOnlyDictionary<string, Keymap> KeySets);

internal static partial class ShellAdapters
{
    public static IOverlayAdapter Overlay { get; } = new OverlayAdapter();

    /// <summary>The press back to the stored layout (work.layout.reset, workspace.reset). The record of a run tells it from a pull at the
    /// panels that ends in the same place. Of a layout that is not in use nothing moves.</summary>
    internal static void LayoutBack(ChromeFrame frame, string? layout)
    {
        if (frame.ResetWorkspace(layout) && (layout ?? frame.Workspace) == frame.Workspace) Overlay.Session.LayoutBack();
    }
}

internal sealed class OverlayAdapter : IOverlayAdapter, IOverlayWindow
{
    private AdapterSeat? _seat;
    private OverlayChrome? _chrome;
    // The number of the solver's own changes in the top bar, and the list that it opens.
    private Button? _number;
    private OwnChangesSheet? _sheet;

    public OverlaySession Session { get; private set; } = new(null);
    public string? Missing => Session.Missing;

    public void Open(HostLibrary library, IntPtr host, bool safeMode, Func<bool> follow)
    {
        Session = new OverlaySession(new NativeHost(library, host, follow));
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
        // After the present: a layout is confirmed once a picture of it is on the screen.
        RenderingServer.FramePostDraw += Session.Drawn;
        seat.Frame.Dragged += Session.Dragged;
        Session.Attach(this);
        // K0: safe mode is the style `plain`, without a layer.
        seat.Frame.SafeLook = Session.SafeMode;
        // Q1.4: the band above the views says it. What is not in use now can only come with another start.
        seat.Frame.States.Say(Special.SafeMode, StateBand.SafeMode(Session.SafeMode, OverlaySession.SafeModeLine), () => seat.Frame.RunRow(SessionLifecycle.Exit));
        if (Session.Off is not null)
        {
            return;
        }
        _number = ChromeWidgets.Tool("", OwnChanges.Title);
        _number.Name = "OwnChangesNumber";
        _number.Pressed += () => _seat?.Run(OwnChanges.OpenRow, null, UserEvent.Click(OwnChanges.OpenRow));
        First(_number);
        _sheet = new OwnChangesSheet(() => seat.Frame.Tokens);
        _sheet.Asked += (row, place) => _seat?.Run(row, place, UserEvent.Click(row));
        _sheet.Copied += (_, _) => _seat?.Frame.Say(OwnChanges.CopiedSixCs);
        seat.Frame.Overlays.AddChild(_sheet);
        // A change by hand has the frame built or painted again; keep, put back and the host's word are the session's.
        seat.Frame.Rebuilt += Count;
        seat.Frame.Recoloured += Count;
        Session.Changed += Count;
        Count();
    }

    private void First(Control tool)
    {
        _seat!.Frame.BarTools.AddChild(tool);
        _seat.Frame.BarTools.MoveChild(tool, 0);
    }

    private string? Standing => Session.State == OverlaySession.InUse ? null : Session.State;

    /// <summary>Whose settings the window changes, in a practice copy (W4.9, W4.10), or null.</summary>
    public string? Copy => CopyWords.Line(PracticeWindow.Own || ShellAdapters.Lifecycle.Open.Copy, Session.Practice);

    public void Whose() => Count();

    private void Count()
    {
        if (_seat is not null && _chrome is { } chrome) chrome.Appearance.Copy = Copy;
        ShellAdapters.Settings.RefreshCopy(Copy);
        D02.ShellSession.Customised();
        if (_seat is null || _number is null || !GodotObject.IsInstanceValid(_number))
        {
            return;
        }
        var own = Session.Own();
        (_number.Visible, _number.Text, _number.TooltipText) = (own.Count > 0, OwnChanges.Chip(own), OwnChanges.Tip(own, Standing));
        if (GodotObject.IsInstanceValid(_sheet))
        {
            _sheet!.Refresh(own, Standing, Copy);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Session.Received;
            RenderingServer.FramePostDraw -= Session.Drawn;
            seat.Frame.Dragged -= Session.Dragged;
            seat.Frame.Rebuilt -= Count;
            seat.Frame.Recoloured -= Count;
            Session.Changed -= Count;
        }
        Session.Detach();
        (_number, _sheet) = (null, null);
        _seat = null;
        _chrome = null;
    }

    public bool Handles(string command, string? argument) => Session.Handles(command, argument);
    public string? Unavailable(string command, string? argument) => Session.Unavailable(command, argument);
    public void Execute(string command, string? argument, UserEvent? asked) => Session.Execute(command, argument, asked);

    // The window, while it is attached.
    private ChromeFrame Frame => _seat!.Frame;
    string IOverlayWindow.Layout => Frame.Workspace;
    bool IOverlayWindow.Built => Frame.Built;
    WorkspaceSet IOverlayWindow.Layouts => Frame.Workspaces;
    FrameModel IOverlayWindow.Model => Frame.Model;
    LayoutKeeps? IOverlayWindow.Keeps => Frame.Keeps;
    LayoutPreviews? IOverlayWindow.Previews => Frame.Previews;
    Appearance IOverlayWindow.Look => _chrome!.Appearance.Look;
    LayoutTracker IOverlayWindow.Tracker => _chrome!.Tracker;
    Keymap IOverlayWindow.Keys => _chrome!.Keys();
    string? IOverlayWindow.KeySet => _chrome!.KeySet();
    IReadOnlyDictionary<string, Keymap> IOverlayWindow.KeySets => _chrome!.KeySets;
    SessionFeed IOverlayWindow.Feed => _seat!.Feed;
    bool IOverlayWindow.Warned => Frame is { Message: not null, MessageWarns: true };
    void IOverlayWindow.TakeLayouts(WorkspaceSet layouts, string? show) => Frame.TakeWorkspaces(layouts, show);
    void IOverlayWindow.TakeKeys(Keymap keys) => _chrome!.TakeKeys(keys);
    void IOverlayWindow.TakeLook(string stored) => _chrome!.Appearance.Edit(a => a.Restore(stored), true, true);
    void IOverlayWindow.UseKeySet(string name) => _chrome!.UseKeySet(name);
    void IOverlayWindow.ResetLayout(string id) => Frame.ResetWorkspace(id);
    void IOverlayWindow.ShowOwn() => _sheet?.Show(Session.Own(), Standing, Copy);
    void IOverlayWindow.SettleKeys() => _chrome!.SettleKeys();
    void IOverlayWindow.TakeReceipts() => _chrome!.TakeReceipts();
    SentCall IOverlayWindow.Send(string row, string args, UserEvent? asked) => _seat!.Send(row, args, asked);
    void IOverlayWindow.Say(string text, bool warns) => Frame.Say(text, warns);
    void IOverlayWindow.Unsay() => Frame.Unsay(LayoutPreviews.IsApplied);

    // Each of these calls ends the keys on their way, and one of them may have opened another solve: the window goes over to
    // that one before it shows what the call did (OverlaySession.Forget). To follow is to ask the host again, so what the call
    // answered is taken first.
    private sealed class NativeHost(HostLibrary library, IntPtr host, Func<bool> follow) : IOverlayHost
    {
        private string _answer = "", _error = "";

        public string? MissingExport => library.MissingOverlayExport();
        public int Open(string folder, bool safeMode) => Shows(Told(library.OverlayOpen(host, folder, safeMode)), follow());
        public int State() => Shows(Told(library.OverlayState(host)), follow());
        public int Lay(string product) => Shows(Told(library.OverlayLay(host, product)), follow());
        public int Preview(string request, out ulong id) => Shows(Told(library.OverlayPreview(host, request, out id)), follow());
        public int Commit(ulong id) => Shows(Told(library.OverlayCommit(host, id)), follow());
        public int Shown(string confirmation) => Shows(Told(library.OverlayShown(host, confirmation)), follow());
        public string Answer() => _answer;
        public string LastError() => _error;

        private (int Code, string Answer, string Error) Told(int code) => (code, library.Answer(host), code == HostLibrary.Ok ? "" : library.LastError(host));

        // Following may have made calls of its own here: this one's answer is the last.
        private int Shows((int Code, string Answer, string Error) told, bool _)
        {
            (_answer, _error) = (told.Answer, told.Error);
            return told.Code;
        }
    }
}
