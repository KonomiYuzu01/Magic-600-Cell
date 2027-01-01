using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Godot;

namespace Magic600.Shell;

// Who writes which file of the shell (K2's wiring round 1, package P1). The later packages work beside each other, so
// each has files of its own, and none edits Shell.cs, ShellChrome.cs or ShellAdapters.cs: these call the package's adapter
// (ShellAdapters.cs), whose defaults say "not in this build". The host's exports of a package are declared the same way.
//
//   Package                                     adapter                      exports                    panel
//   P2 the session's lifecycle                  ShellAdapters.Lifecycle.cs   HostLibrary.Lifecycle.cs   D02/ShellSession.cs
//   P3 documents, recorder and views            ShellAdapters.Services.cs    HostLibrary.Services.cs    D02/ShellDocuments.cs
//   P8 research                                 ShellAdapters.Research.cs    HostLibrary.Research.cs    D02/ShellResearch.cs
//   C1 the overlay file and safe mode, and      ShellAdapters.Overlay.cs     HostLibrary.Overlay.cs     none
//   C2 the layouts, keymap and theme over it
//
// Layout and keymap code belongs to C1 and C2; a panel's code belongs to the panel's own package.
// Shell.Results.cs and tools/looklab/app/Chrome/Model/Receipts.cs hold what the window knows of a command: it comes from
// the host's receipts alone, and no package reads m6h_receipts or m6h_jobs beside them.

/// <summary>
/// The shell's root node. The window's background is transparent, so that the core's composition layer beneath the
/// window shows through where the UI draws nothing (route B, accepted for now by the owner on 18 Nov 2026, pending
/// three owner-machine checks).
/// </summary>
/// <remarks>
/// Step S4, a draft that was never launched: when the environment names the core library (M600_CORE_DLL), the host
/// library (M600_HOST_DLL) and the assets folder (M600_ASSETS), each an absolute path, the shell opens the core's
/// surface under the whole window, creates the host over it and submits one frame per process step. Without them it
/// shows the empty window as before. Step S5: when M600_EVENTS_DIR is set as well, <see cref="EventLog"/> records
/// every submitted frame and every confirmed presentation with its display time. Route B's check B1: when
/// M600_INPUT_ECHO is 1, a panel over the view echoes every key press and mouse click the window receives, and
/// <see cref="InputLog"/> records them; the echo works with or without the core. Charter E2's turns (a draft): when
/// M600_SESSION_DIR (a new folder) and M600_TWIST_MENU (the twist menu's record file) are set as well, the host opens
/// a session there, every key with a W3C code goes through its input router (<see cref="KeyChord"/>), a committed
/// twist is adopted and shown, <see cref="EventLog"/> writes a key row per measured press, and the close runs the
/// session's correctness control. K2 P2: such a run sets M600_MEASURED as well and keeps that session. In any other window
/// the solver makes and resumes solves, and M600_SESSION_DIR names at most the one that is resumed first
/// (<see cref="SessionLifecycle"/>). C9 U3 (a draft): with the event log, the run row names the core's swap chain, and
/// every Godot frame that follows a submitted 3D frame gets a ui_frame row (<see cref="EventLog"/> says when its times
/// are read). C9 U8 (a draft): the run row names the window and the puzzle (M600_PUZZLE; Jumble on runs only with a
/// session, which the host opens in the jumbled puzzle), and when M600_LX4 is 1 the shell creates LX-4's module
/// (<see cref="IShellModule"/>), which receives
/// the window's messages through <see cref="WindowHook"/> before Godot does, and every submitted and presented frame.
/// Charter E3 (C9 U6, a draft): when M600_SESSION_FIXTURE names a session fixture's record, M600_SESSION_DIR is a
/// fresh copy of its session, which the host reopens at the revision that counts the fixture's presses; when
/// M600_RUNTIME names the c600-runtime binary, the host starts the language runtime's process; with the event log,
/// <see cref="StartupLog"/> records both and the first correct frame, and when M600_EXIT_AT_FIRST_FRAME is 1 the shell
/// quits once that frame is shown. The live editor (<see cref="Editor.EditorPanel"/>), the write-check-run flow of a .6cs
/// macro over the editor library (M600_EDITOR_DLL), is the frame's pane `editor`, or with M600_EDITOR a panel in a window
/// without a frame; while its code field has the focus, the keys go on to it as well as to the session's router.
/// </remarks>
public partial class Shell : Control
{
    private CoreLibrary? _core;
    private HostLibrary? _hostLibrary;
    private CoreSurface? _surface;
    /// <summary>The host's model loads (charter E3's startup), from m6h_preload until m6h_create_preloaded takes them.
    /// </summary>
    private IntPtr _preload;
    private IntPtr _host;
    private EventLog? _log;
    private InputLog? _input;
    private Label? _echo;
    private long _presses;
    private long _clicks;
    private string _lastPress = "none";
    private string _lastClick = "none";
    private bool _hadFocus;
    private bool _session;
    /// <summary>Brief SF2: posted keys waiting for their commit answer, by ticket.</summary>
    private readonly Dictionary<ulong, PostedKey> _posted = new();

    private sealed record PostedKey(string Chord, long Qpc, bool StaticMotion, long Arming, long Posted, bool Row = false)
    {
        public Magic600.Chrome.MotionKey Key { get; init; }
    }
    /// <summary>The engine revision of the newest presentation the core confirmed.</summary>
    private ulong _shownRevision;
    /// <summary>The shown revision at which ADR-D02 last bound a sample state to the session (B5).</summary>
    private ulong? _boundRevision;
    // The engine revision the last submitted frame drew: the adopted head, shown on screen or not.
    private ulong _adoptedRevision;
    private long? _tintAdoptedAt;
    private Vector2I _size;
    /// <summary>The 3D frame submitted in this process frame, for the next ui_frame row.</summary>
    private ulong? _submittedThisFrame;
    private long _preDrawQpc;
    private bool _uiFrames;
    // SF6 (27 Nov 2026): the frame thread's marks in one Godot frame, noted only while the event log is on. A frame whose
    // post-draw follows the last one by over 25 ms writes them as a "hole" steps row (FrameHole): each part runs from
    // the mark before it to its own, so the parts tile the frame thread's time between the two post-draws.
    private enum Mark { Tree, First, Shell, Keys, Openings, Apply, Frame, Presented, Shown, Bind, Last, Deferred, Count }
    private static readonly string[] MarkParts =
        { "idle", "tree", "early", "keys", "openings", "apply", "m6h_frame", "presented", "shown", "bind", "late",
          "deferred" };
    private long _nodesAtShell, _nodesAtBind, _objectsAtShell;
    // The deferred marks the bind queued (each after the deferred calls of its part), in queue order.
    private readonly List<(string Name, long At)> _queued = new();
    private void Queue(string name) => Callable.From(() => _queued.Add((name, EventLog.Now()))).CallDeferred();
    private static long Count(Performance.Monitor monitor) => (long)Performance.GetMonitor(monitor);
    private readonly long[] _marks = new long[(int)Mark.Count];
    private long _lastDrawn;
    private TimeSpan _gcPause;
    private int _gcCount;
    private SceneTree? _markedTree;
    private void Note(Mark mark)
    {
        if (_uiFrames)
        {
            _marks[(int)mark] = EventLog.Now();
        }
    }
    private readonly List<IShellModule> _modules = new();
    /// <summary>The live editor, one of <see cref="_modules"/> where the window has one (<see cref="EditorAdapter"/>).</summary>
    private Editor.EditorPanel? _editor;
    private StartupLog? _startup;
    /// <summary>The engine revision the session opened at (charter E3's R0).</summary>
    private ulong _openRevision;
    /// <summary>The first submitted frame that draws R0 over a publication of R0 or later.</summary>
    private ulong? _firstSubmitted;
    /// <summary>The first confirmed presentation of that frame or a later one: its sequence and display time.</summary>
    private (ulong FrameId, ulong DisplayQpc)? _firstShown;
    private bool _exitAtFirstFrame;
    private readonly HostLibrary.Presented[] _presented = new HostLibrary.Presented[16];
    /// <summary>The frame (A5): the chrome library over the window. Null unless M600_CHROME is 1.</summary>
    private ShellChrome? _chrome;
    private bool _contextMenuPress;
    /// <summary>True while the context menu or a solve's question holds the pointer: Turn and ViewAt then answer nothing.
    /// </summary>
    private bool _menuPointer;
    /// <summary>The window rectangle the core's surface has, the one the frame's opening asks for, and for how many
    /// process steps it has asked for it.</summary>
    private Rect2I _area;
    // ADR-D02 (owner, 26 November 2026): with --d02 a drag in the Global opening turns the camera as Look Lab's does.
    private static D02.ShellCamera _camera => D02.ShellJumble.Camera;
    private Rect2I _wanted;
    private int _steady;
    // ADR-D02 B18c: Local is open (with --d02), the cap it is focused on (-1 before the first step), and the two openings
    // the pane table was last set for (both empty while one-view frames are drawn).
    private bool _localOpen;
    // ADR-D02 B23: Global is drawn as the Hopf rings, so its camera is the linked 3D spin (the ring sheet ignores it).
    private bool _hopf;
    private int? _localCap = -1;
    private bool _localHidden;
    private const string HiddenLocalWords = "Local is hidden (view.local shows it again on its cap, linked to Global).";
    private (Rect2I Global, Rect2I Local) _paned;
    private bool _panedSplit; // ADR-D02 B20: whether the pane table holds the held split's two copies
    private (bool On, bool Antipode) _panedRaw; // ADR-D02 B21: the raw view the pane table holds
    private double? _localRaw; // ADR-D02 B21: the raw view's clip Local's focus was sent with (null: no raw view)
    private Magic600.Chrome.PaneLayout? _layout;

    public override void _Ready()
    {
        // ADR-D02's watched start (B4): when Godot activated the window, the foreground goes straight back.
        if (D02.ShellJumble.On)
        {
            D02.D02Window.Settle();
        }
        GetViewport().TransparentBg = true;
        InitUnit();
        WindowIcon.Show();
        // K2 gap package 14: a practice copy's window has its title before its solve opens.
        if (PracticeWindow.Own) GetWindow().Title = PracticeWindow.Titled(GetWindow().Title, true);
        if (InputLog.Requested())
        {
            CreateEcho();
            try
            {
                _input = InputLog.FromEnvironment();
            }
            catch (Exception error)
            {
                GD.PushError($"the input log did not open: {error.Message}");
            }
        }
        var core = System.Environment.GetEnvironmentVariable("M600_CORE_DLL");
        var host = System.Environment.GetEnvironmentVariable("M600_HOST_DLL");
        var assets = System.Environment.GetEnvironmentVariable("M600_ASSETS");
        if (string.IsNullOrEmpty(core) || string.IsNullOrEmpty(host) || string.IsNullOrEmpty(assets))
        {
            OpenChrome();
            return;
        }
        try
        {
            Open(core, host, assets);
            // D02-CU-01: a close of the window runs the session's correctness control off this thread (BeginClose).
            // K2 P2 and P3: with the session's lifecycle or its services every close goes there, the one way out: a solve can open
            // later, and what would be lost is asked about first.
            if (ControlOnClose || ShellAdapters.Lifecycle.Missing is null || ShellAdapters.Services.Missing is null)
            {
                GetTree().AutoAcceptQuit = false;
            }
        }
        catch (Exception error)
        {
            GD.PushError($"the core did not open: {error.Message}");
            // K2 P2: a session may be open already. What it would lose is asked about before the host goes, as at every end.
            // Before the frame stands nothing was typed, and what the last exit kept is in the session's log still.
            if (!ShellAdapters.Services.Leaves(BeginClose))
            {
                GetTree().AutoAcceptQuit = false;
            }
            else
            {
                CloseCore();
                if (PracticeWindow.MustOpen)
                {
                    GetTree().Quit(SessionLifecycle.UnopenedExit);
                    return;
                }
            }
        }
        OpenChrome();
        NoteSolve();
        // A copy that the host refused to open throws nothing. In the record it did not open all the same.
        if (PracticeWindow.MustOpen && !ShellAdapters.Lifecycle.Open.IsOpen) GetTree().Quit(SessionLifecycle.UnopenedExit);
    }

    /// <summary>K2 P2: the solve that the window's start named opens with the frame, and the run's logs take its opening and
    /// its puzzle from the host, not from the options. A solve that was refused leaves no opening in them.</summary>
    private void NoteSolve()
    {
        if (!_session || !ShellAdapters.Lifecycle.Durable || _hostLibrary is not { } library)
        {
            return;
        }
        _startup?.SessionOpened(EventLog.Now());
        if (_log is { } log && library.StateDigest(_host) == HostLibrary.Ok)
        {
            log.Opened(EventLog.Puzzles[Magic600.Chrome.JumbleFeed.Read(library.Answer(_host), (long)_openRevision).Mode ? 1 : 0]);
        }
    }

    /// <summary>
    /// Opens the frame (A5): the chrome library and the design data that build_shell.py staged, with the Global view as
    /// an opening over the core's picture when the core is open. Without M600_CHROME=1 the window stays bare, as every measured run has it.
    /// </summary>
    private void OpenChrome()
    {
        if (FrameFolder() is not { } folder)
        {
            return;
        }
        try
        {
            _chrome = new ShellChrome(this, folder, _host != IntPtr.Zero, () => RotationLinked);
            if (_evidence != null && _chrome.Jumble is { } jumble) jumble.Evidence = _evidence.Evidence;
            // ADR-D03 C5: both main views' status lines name the sticker under the pointer (the shared pick's hover).
            if (D02.ShellJumble.On)
            {
                var frame = _chrome.Frame;
                // ADR-D03 C4 and C6: track C's dump reads the frame (its pane heads and the texts that do not fit).
                D03.RowsC.Frame = () => _chrome?.Frame;
                // ADR-D03 C23: the views' lines name the pick and the menu only while a session is open.
                D03.ViewLines.Session = () => _session;
                // ADR-D03 D18: track D's dump reads the drag out of a view.
                D03.RowsD.ViewDrag = _viewDrag;
                frame.PaneMarksShown = true;
                // Track C's hooks go with this chrome: cleared when its frame leaves the tree, unless a newer chrome set them.
                var made = _chrome;
                frame.TreeExiting += () =>
                {
                    if (!ReferenceEquals(_chrome, made)) return;
                    D03.RowsC.Sample = null;
                    D03.RowsC.Frame = null;
                    D03.ViewLines.Session = null;
                    D03.RowsD.ViewDrag = null;
                };
                frame.HoverName = () => D02.ShellPick.HoverAtPointer is { } hover
                    ? new Magic600.Chrome.PieceInspection(hover.Piece, hover.Sticker, hover.Cell, D02.ShellJumble.Feed.State.Mode, null) { Awaits = false }.Line : null;
                Action refresh = frame.RefreshHover;
                D02.ShellPick.Changed += refresh;
                frame.TreeExiting += () => D02.ShellPick.Changed -= refresh;
            }
            if (_chrome.Sample is { } sample && D02.ShellJumble.On)
            {
                WireSample(sample);
                // ADR-D03 C1: track C's dump reads the strip's anchors from the sample mount.
                D03.RowsC.Sample = () => _chrome?.Sample;
            }
            WireGrip();
            AttachResults(_chrome);
            if (_echo is { } echo)
            {
                MoveChild(echo, -1);
            }
        }
        catch (Exception error)
        {
            GD.PushError($"the frame did not open: {error.Message}");
        }
    }

    /// <summary>The design folder of a window that gets the frame, or null for one that stays bare.</summary>
    private static string? FrameFolder() =>
        System.Environment.GetEnvironmentVariable("M600_CHROME") == "1" ? ShellChrome.DesignFolder() : null;

    /// <summary>K2 C1, C2: safe mode, asked for by launch.py --safe-mode or by Shift held from the start on: down when the shell
    /// is made, and still down when the solver's file would be read, before the first picture.</summary>
    private readonly bool? _shiftAtStart = PlatformKeys.ShiftHeld();
    private bool SafeModeAsked() =>
        OverlaySession.AsksSafeMode(System.Environment.GetEnvironmentVariable(OverlaySession.SafeModeVariable), _shiftAtStart, PlatformKeys.ShiftHeld());

    /// <summary>ADR-D01.41: the rotation link the frames mark: none without Local, else whether Local is linked.</summary>
    internal bool? RotationLinked => _localOpen ? D02.ShellLocal.Linked : null;

    // ADR-D01.22 under --d02: Global's shape as last sent (cell shrink, sticker shrink, d4 and the opening's zoom, which
    // the wheel scales) and its projection, or null while the core is not open; and each view's frame field as last seen.
    private float[]? _globalShape;
    private uint _globalProjection = HostLibrary.ProjectionPerspective;
    private readonly Dictionary<string, double> _frameSeen = new(StringComparer.Ordinal);
    // The owner's pan (1 December 2026) as last sent to the core (m6h_set_view_pan, the host's version 16), in whole
    // target pixels, by view; a view with no entry is sent its pan at the next step.
    private readonly Dictionary<ulong, (int X, int Y)> _panSent = new();

    /// <summary>
    /// Sample mode under --d02: the hooks of the shared library that the host sets. ADR-D01.62: the strip's anchors sit
    /// where the core draws each view (its own projection, ported to Chrome/Model/CorePlaces.cs). ADR-D01.22: a View
    /// edit in the inspector is drawn on the view it is written for, and Global's section starts from what is drawn.
    /// </summary>
    private void WireSample(LookLab.App.Live.SampleMount sample)
    {
        var opening = D02.ShellShape.Read(D02.ShellShape.OpeningPath());
        if (sample.Places is { } places)
        {
            // ADR-D03 C2: under a Hopf chart the anchors are placed by the chart Global draws (Chrome/Model HopfChart).
            // The owner's pan: the anchors move with the picture (Panned).
            sample.GlobalView = () => _chrome?.Opening() is not { Size.X: > 0, Size.Y: > 0 } g ? null
                : WithHopfChart(GlobalProjection(opening, (double)g.Size.X / g.Size.Y), places) is { } drawn
                    ? Panned(drawn, HostLibrary.View, g.Size.X, g.Size.Y) : null;
            sample.LocalView = () => _chrome?.LocalOpening() is { Size.X: > 0, Size.Y: > 0 } l
                && LocalProjection(places, (double)l.Size.X / l.Size.Y) is { } local
                    ? Panned(local, HostLibrary.Local, l.Size.X, l.Size.Y) : null;
        }
        if (_host == IntPtr.Zero || _hostLibrary is null)
        {
            return;
        }
        // Global's shape was set from opening.json when the core opened (Open): the section shows what is drawn.
        _globalShape = opening;
        sample.Views.Sync("Global", Magic600.Chrome.ViewFields.CellShrink, opening[0]);
        sample.Views.Sync("Global", Magic600.Chrome.ViewFields.StickerShrink, opening[1]);
        foreach (var view in Magic600.Chrome.ViewFields.Views)
        {
            _frameSeen[view] = sample.Views.Value(view, Magic600.Chrome.ViewFields.Frame);
        }
        sample.ApplyView = ApplyView;
    }

    /// <summary>
    /// ADR-D01.22: draws a view's View fields on the core (cell shrink, sticker shrink and projection; 1 is
    /// orthographic) and answers why it did not, or null. Global's shape keeps the wheel's zoom; Local's new shape and
    /// focus are sent again by the follow code at the next step. The core draws no frame marks, so the frame field is
    /// answered with a reason.
    /// </summary>
    private string? ApplyView(string view, Magic600.Chrome.ViewFields fields)
    {
        if (_host == IntPtr.Zero || _hostLibrary is not { } library)
        {
            return "the core is not open";
        }
        var cell = (float)fields.Value(view, Magic600.Chrome.ViewFields.CellShrink);
        var sticker = (float)fields.Value(view, Magic600.Chrome.ViewFields.StickerShrink);
        var projection = fields.Value(view, Magic600.Chrome.ViewFields.Projection) == 1
            ? HostLibrary.ProjectionOrthographic : HostLibrary.ProjectionPerspective;
        if (view == "Global" && _globalShape is { } global)
        {
            var shape = new[] { cell, sticker, global[2], global[3] };
            var code = D02.ShellShape.Set(library, _host, HostLibrary.View, shape);
            if (code == HostLibrary.Ok)
            {
                code = D02.ShellShape.ApplyZoom(library, _host, HostLibrary.View, D02.ShellJumble.Zoom.Factor(HostLibrary.View));
            }
            if (code == HostLibrary.Ok)
            {
                code = library.SetViewFocus(_host, HostLibrary.View, projection, HostLibrary.FocusNone, -1, 1);
            }
            if (code != HostLibrary.Ok)
            {
                return $"the core refused it ({code}: {library.LastError(_host)})";
            }
            _globalShape = shape;
            _globalProjection = projection;
            // ADR-D03 D18: the view fields changed Global's picture, so the hover pick in hand shows the one before.
            // Local's fields are sent where its cap and its panes are laid again, and say so there.
            D02.ShellPick.ViewMoved();
        }
        else if (view == "Local" && _localOpen && _localShape is { } local)
        {
            _localShape = local with { Projection = projection, Gap = 1 - cell, StickerShrink = sticker };
            _localCap = -1;
            _paned = default;
        }
        else
        {
            return $"{view} is not open";
        }
        var frame = fields.Value(view, Magic600.Chrome.ViewFields.Frame);
        if (_frameSeen.TryGetValue(view, out var seen) && seen != frame)
        {
            _frameSeen[view] = frame;
            return "no frame marks are drawn in this build; the value is kept";
        }
        return null;
    }

    /// <summary>A row-major 4×4 rotation from one sent column-major as it lies (see <see cref="SpinOf"/>).</summary>
    private static double[] Transposed(double[] m)
    {
        var t = new double[16];
        for (var i = 0; i < 16; i++)
        {
            t[i] = m[i % 4 * 4 + i / 4];
        }
        return t;
    }

    private void Open(string core, string host, string assets)
    {
        var coreLibrary = _core = CoreLibrary.Load(core);
        var hostLibrary = _hostLibrary = HostLibrary.Load(host);
        BeginEvidence(hostLibrary);
        var puzzle = EventLog.PuzzleFromEnvironment();
        var session = System.Environment.GetEnvironmentVariable("M600_SESSION_DIR");
        var menu = System.Environment.GetEnvironmentVariable("M600_TWIST_MENU");
        var withSession = !string.IsNullOrEmpty(session) && !string.IsNullOrEmpty(menu);
        // K2 P1: a build with the session's lifecycle (P2) opens sessions later too, so the exact model loads with it.
        var opens = withSession || ShellAdapters.Lifecycle.Missing is null;
        if (puzzle != EventLog.Puzzles[0] && !opens)
        {
            // The jumbled puzzle exists only in a session: the host enters it with jumble.on at the session's start.
            throw new NotSupportedException(
                $"the shell runs {puzzle} only with a session (M600_SESSION_DIR and M600_TWIST_MENU)");
        }
        // Charter E3's startup (a draft): the host loads the model on threads of its own while the core's surface
        // opens, and with a session the exact model the session's twist menu reads.
        Require(hostLibrary, "m6h_preload", hostLibrary.Preload(assets, opens, out _preload));
        var hwnd = DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle);
        var window = (IntPtr)hwnd;
        _size = DisplayServer.WindowGetSize();
        _area = new Rect2I(Vector2I.Zero, _size);
        // The core opens Godot's own adapter, not DXGI's first hardware adapter (C9 U4).
        var device = RenderingServer.GetRenderingDevice()
            ?? throw new InvalidOperationException("the shell needs Godot's rendering device");
        var adapter = device.GetDriverResource(RenderingDevice.DriverResource.PhysicalDevice, default, 0);
        var surface = _surface = CoreSurface.Open(coreLibrary, adapter, (ulong)hwnd, 0, 0, (uint)_size.X, (uint)_size.Y);
        var preload = _preload;
        _preload = IntPtr.Zero;
        var code = hostLibrary.CreatePreloaded(coreLibrary, surface.Context, preload, out _host);
        if (code != HostLibrary.Ok)
        {
            throw new InvalidOperationException(
                $"m6h_create_preloaded answered {code}: {hostLibrary.LastError(IntPtr.Zero)}");
        }
        if (D02.ShellJumble.On)
        {
            hostLibrary.BindPreviewCore(_host, core);
        }
        // K2 C1, C2: the solver's customisations are read before a session opens with its keys. A window without the frame
        // and sample mode leave them alone.
        if (FrameFolder() is not null && !ShellChrome.SampleOn)
        {
            ShellAdapters.Overlay.Open(hostLibrary, _host, SafeModeAsked(), FollowSolve);
        }
        Require(hostLibrary, "m6h_set_viewport", hostLibrary.SetViewport(_host, (uint)_size.X, (uint)_size.Y));
        // ADR-D02 (owner, 26 November 2026: smaller stickers): with --d02 the view takes the owner's opening shape.
        Require(hostLibrary, "m6h_set_view_shape", D02.ShellShape.Apply(hostLibrary, _host));
        // ADR-D02 B23 and B22 (bare): with --d02 and an opening file that names the Hopf rings or the ring sheet, Global
        // opens on it; the rings turn with the linked 3D spin, the sheet lies flat.
        var layout = D02.ShellJumble.On ? D02.ShellHopf.Kind(D02.ShellShape.OpeningPath()) : D02.ShellHopf.Chain;
        if (layout != D02.ShellHopf.Chain && !D02.ShellHopf.Opens(layout))
        {
            GD.PushWarning("ADR-D02 B22: the ring sheet is held back (it hangs the GPU); Global opens on the chain");
            layout = D02.ShellHopf.Chain;
        }
        if (layout != D02.ShellHopf.Chain)
        {
            Require(hostLibrary, "m6h_set_view_layout", hostLibrary.SetViewLayout(_host, HostLibrary.View,
                D02.ShellHopf.Layout(D02.ShellHopf.RingsPath(), layout)));
            _hopf = layout == D02.ShellHopf.Rings;
            _camera.Dirty = true; // the first step sends the spin as Global's camera
            D02.ShellHopf.Took(layout);
        }
        // ADR-D02 B18c: with --d02 Local opens beside Global with its own shape, hidden until a cap is named.
        if (D02.ShellJumble.On)
        {
            OpenLocal(hostLibrary);
        }
        _log = EventLog.FromEnvironment();
        if (_log is { } log)
        {
            log.Describe(window, puzzle);
            log.Customised(() => (ShellAdapters.Overlay.Session.Digest, ShellAdapters.Overlay.Session.Differs));
            log.SwapChain(surface.SwapChain());
            RenderingServer.FramePreDraw += OnFramePreDraw;
            RenderingServer.FramePostDraw += OnFramePostDraw;
            _uiFrames = true;
            // SF6: the start of the tree's process step, and the first and the last node's _Process.
            _markedTree = GetTree();
            _markedTree.ProcessFrame += OnTreeProcess;
            AddChild(new FrameMark { ProcessPriority = int.MinValue, At = () => Note(Mark.First) }, false, InternalMode.Front);
            // The last node also queues a deferred mark: the calls queued while the nodes processed run before it, and
            // what they queue in turn (a container's sort, a minimum size, a redraw) after it, in "flush".
            AddChild(new FrameMark
            {
                ProcessPriority = int.MaxValue,
                At = () =>
                {
                    Note(Mark.Last);
                    Callable.From(() => Note(Mark.Deferred)).CallDeferred();
                },
            }, false, InternalMode.Back);
            _gcPause = GC.GetTotalPauseDuration();
            _gcCount = GC.CollectionCount(0);
            _startup = StartupLog.FromEnvironment();
        }
        if (ShellAdapters.Lifecycle.Start(hostLibrary, _host) is { } started)
        {
            _openRevision = started.Revision;
            _startWords = started.Why;
            _session = started.Revision != 0;
            if (_session)
            {
                _startup?.SessionOpened(EventLog.Now());
            }
        }
        else if (withSession)
        {
            var fixture = System.Environment.GetEnvironmentVariable("M600_SESSION_FIXTURE");
            var puzzleCode = (uint)Array.IndexOf(EventLog.Puzzles, puzzle);
            var opened = hostLibrary.OpenSession(_host, puzzleCode, session!, menu!,
                string.IsNullOrEmpty(fixture) ? null : fixture, out _openRevision);
            Require(hostLibrary, "m6h_open_session", opened);
            _startup?.SessionOpened(EventLog.Now());
            _session = true;
            _log?.Opened(puzzle);
        }
        var runtime = System.Environment.GetEnvironmentVariable("M600_RUNTIME");
        if (!string.IsNullOrEmpty(runtime))
        {
            Require(hostLibrary, "m6h_load_runtime", hostLibrary.LoadRuntime(_host, runtime));
            _startup?.RuntimeLoaded(EventLog.Now());
        }
        _exitAtFirstFrame = System.Environment.GetEnvironmentVariable("M600_EXIT_AT_FIRST_FRAME") == "1";
        if (System.Environment.GetEnvironmentVariable("M600_LX4") == "1")
        {
            _modules.Add(new Lx4.Lx4Module(new ShellContext(window, this, _log, hostLibrary, _host)));
        }
        if (System.Environment.GetEnvironmentVariable("M600_LX2") == "1")
        {
            _modules.Add(new Lx2.Lx2Module(new ShellContext(window, this, _log, hostLibrary, _host)));
        }
        AttachUnitModule(window);
        if (_modules.Count > 0)
        {
            WindowHook.Install(window, _modules);
        }
        // After the hook: the editor reads none of the window's messages, so a window with nothing else has no hook.
        _editor = ShellAdapters.Editor.Open(new ShellContext(window, this, _log, hostLibrary, _host), FrameFolder() is not null);
        if (_editor is not null)
        {
            _modules.Add(_editor);
        }
    }

    /// <summary>Calls every module; a module's exception is reported and never stops the shell's own work.</summary>
    private void EachModule(Action<IShellModule> call)
    {
        foreach (var module in _modules)
        {
            try
            {
                call(module);
            }
            catch (Exception error)
            {
                GD.PushError($"a shell module failed: {error.Message}");
            }
        }
    }

    /// <summary>Routes a key event to the session: a key-down's press goes to the log; a key-up releases it.</summary>
    private void Turn(InputEventKey key, long qpc, Magic600.Chrome.PressFacts? saw = null, bool second = false)
    {
        if (!_session || KeyChord.Code(key.PhysicalKeycode) is not { } code)
        {
            return;
        }
        // P4-02: a key acts on what the solver saw when it went down, so its facts are taken now and go with it, queued
        // behind a sweep or not. A click that turns brings those of its own moment.
        var facts = saw ?? default;
        if (key.Pressed && saw is null && _hostLibrary is { } library && library.KeyFacts(_host, out facts) != HostLibrary.Ok)
        {
            NoFacts(library, key.Echo);
            if (second) _group.Kept(second);
            return;
        }
        var input = new Magic600.Chrome.MotionKey(code, KeyChord.Chord(key, code), key.Pressed, key.Echo, qpc, facts,
            key.Pressed ? _chrome?.RowOf(key) : null) { Second = second };
        if (key.Pressed && !key.Echo) _group.Went(input.Chord);
        if (!D02.ShellJumble.On || !D02.ShellMotion.TryQueue(input, SendTurn))
        {
            SendTurn(input, false);
        }
    }

    private void SendTurn(Magic600.Chrome.MotionKey key, bool staticMotion)
    {
        if (!_session || _hostLibrary is not { } library) return;
        // K2 P4-02: a key of the preview is the window's; the session's router never hears of it.
        if (key.Own is { } own)
        {
            if (staticMotion) own = own with { Still = true };
            if (key.Pressed && !key.Echo) RunOwnKey(own, key.Qpc);
            return;
        }
        if (!key.Pressed)
        {
            library.KeyUp(_host, key.Code);
            return;
        }
        var (chord, qpc) = (key.Chord, key.Qpc);
        if (D02.ShellExplore.State.KeyRefusal(key) is { } refusal)
        {
            if (!key.Echo)
            {
                _chrome?.Frame.Say(refusal, true);
                _evidence?.Evidence(4, qpc);
                _group.Kept(key.Second);
            }
            return;
        }
        // K2 P3: a text that the session refused is not left behind by a key that goes back in the history, where another
        // session may open, or by a macro's key.
        if ((Magic600.Chrome.SessionRows.HostBinds(Magic600.Chrome.SessionRows.Undo, chord) || Magic600.Chrome.SessionRows.HostBinds(Magic600.Chrome.SessionRows.Redo, chord)
            || chord == Editor.EditorPanel.Key) && ShellAdapters.Services.Held() is { } held)
        {
            if (!key.Echo)
            {
                _chrome?.Frame.Say(held, true);
                _evidence?.Evidence(5, qpc);
                _group.Kept(key.Second);
            }
            return;
        }
        // Brief SF2: the key goes to the host's ordered key queue and the frame thread keeps drawing; its commit, the
        // journal write and the digests run on the host's key worker. A twist key arms its certified row (ADR-D02 B18
        // rest), which the worker reads just before the key, at the head the key will twist. Nothing of the key shows
        // until its answer arrives (PollKeys).
        var arming = EventLog.Now();
        (uint Cap, ulong Item)? arm = null;
        if (D02.ShellJumble.On && !key.Echo)
        {
            D02.ShellGrip.CancelGesture();
            arm = D02.ShellTurn.ArmFor(chord);
        }
        var code = library.KeyPost(_host, chord, key.Echo, arm is not null, arm?.Cap ?? 0, arm?.Item ?? 0, key.Facts, out var ticket);
        if (code != HostLibrary.Ok)
        {
            Refused($"m6h_key_post_as {chord}: {code}", library.LastError(_host), key.Echo);
            _evidence?.Evidence(6, qpc);
            _group.Kept(key.Second);
            FollowSolve();
            return;
        }
        // Under reduced motion no twist sweeps (its rows are 0 s), so the key is static and holds no queue.
        staticMotion |= !D02.ShellMotion.Sweeps;
        _posted[ticket] = new PostedKey(chord, qpc, staticMotion, arming, EventLog.Now()) { Key = key };
        _evidence?.Evidence(2, qpc, ticket);
        D02.ShellMotion.KeyPosted(staticMotion);
        FollowSolve();
    }

    /// <summary>Brief SF2: applies every commit answer that is ready, in press order; then the host hands the keys still
    /// waiting to its worker.</summary>
    private void PollKeys(HostLibrary library)
    {
        while (_session)
        {
            if (library.KeyPoll(_host, out var answer) != HostLibrary.Ok)
            {
                GD.PushWarning($"m6h_key_poll: {library.LastError(_host)}");
                FollowSolve();
                return;
            }
            // K2 P2: the key may have opened another solve. Its keys are forgotten then, this one among them.
            FollowSolve();
            if (answer.Ticket == 0) break;
            Answered(library, answer);
        }
        FollowAct(library);
        // While a long act runs no key waits for it: the host refuses each.
        var waiting = false;
        foreach (var posted in _posted.Values) waiting |= !posted.StaticMotion && _act is null;
        D02.ShellMotion.KeysAnswered(_posted.Count, waiting);
    }

    private void Answered(HostLibrary library, HostLibrary.KeyAnswer answer)
    {
        if (!_posted.Remove(answer.Ticket, out var posted))
        {
            // A queued key-up or focus loss is answered only when it failed.
            if (answer.Code != HostLibrary.Ok) GD.PushWarning($"m6h_key_up {answer.Ticket}: {answer.Code}: {library.LastError(_host)}");
            return;
        }
        if (_evidence == null) { ApplyAnswer(library, answer, posted); return; }
        var previous = _received;
        _evidence.Evidence(8, _received = posted.Qpc);
        try { ApplyAnswer(library, answer, posted); }
        finally { _evidence?.Evidence(8, _received = previous); }
    }

    private void ApplyAnswer(HostLibrary library, HostLibrary.KeyAnswer answer, PostedKey posted)
    {
        var (chord, qpc) = (posted.Chord, posted.Qpc);
        var handled = EventLog.Now();
        if (answer.Code != HostLibrary.Ok)
        {
            Refused($"m6h_key_down {chord}: {answer.Code}", library.LastError(_host), false, posted.Row);
            return;
        }
        if (answer.Press == HostLibrary.PressCommitted)
        {
            D02.ShellTurn.Armed(answer.RowStatus == 1 ? library.KeyRow(_host, answer.Ticket, answer.RowRevision) : null);
            var rowed = EventLog.Now();
            _log?.Press(qpc, handled, answer.EngineRevision);
            var chromeParts = _log != null ? new List<(string Name, long From, long To)>() : null;
            D02.ShellJumble.BindParts = chromeParts;
            try
            {
                // K2 P1: the History dock, the echo and what can run follow the receipt; the chord says nothing.
                TakeReceipts();
            }
            finally
            {
                D02.ShellJumble.BindParts = null;
            }
            var chromed = EventLog.Now();
            D02.ShellTurn.Committed(answer.EngineRevision, posted.StaticMotion);
            var turned = EventLog.Now();
            D02.ShellStyle.Committed(answer.EngineRevision);
            // SF (27 Nov 2026), SF2: the steps of a committed key, only while the event log is on. "post" is the frame
            // thread's at the press; "queued" runs on the host's key worker (the commit) while frames go on; the rest
            // are the frame thread's at the answer.
            if (_log is { } keyLog)
            {
                var keySteps = new List<(string Name, long From, long To)> { ("post", posted.Arming, posted.Posted), ("queued", posted.Posted, handled),
                        ("row", handled, rowed), ("chrome", rowed, chromed), ("turn", chromed, turned), ("style", turned, EventLog.Now()) };
                foreach (var group in (chromeParts ?? new()).GroupBy(p => p.Name))
                {
                    keySteps.Add(("chrome." + group.Key, 0, group.Sum(p => p.To - p.From)));
                }
                keyLog.Steps("key", qpc, keySteps.ToArray());
            }
        }
        else if (answer.Press == HostLibrary.PressRefused)
        {
            _log?.Press(qpc, handled, 0);
            TakeReceipts();
            D02.ShellTurn.Refused();
        }
        else if (answer.Press == HostLibrary.PressOther)
        {
            TakeReceipts();
            // An undo or redo also hands out a revision whose adoption is pending (the host defers its head as for a
            // twist), so LF1's slice and status sends cover it: its first frame never draws without the status bytes.
            if (answer.EngineRevision != 0) D02.ShellStyle.Committed(answer.EngineRevision);
        }
        if (posted.Key is { Pressed: true, Echo: false } key) SayOfNothing(answer.Press, key);
    }

    private void CreateEcho()
    {
        // ADR-D03 C6 (D03-P-11): the echo's colours by name (EchoColours), with the values it has always drawn.
        var style = new StyleBoxFlat { BgColor = EchoColour(Magic600.Chrome.EchoColours.Backdrop) };
        style.SetContentMarginAll(12);
        _echo = new Label { Position = new Vector2(16, 16), MouseFilter = MouseFilterEnum.Ignore, Text = EchoText() };
        _echo.AddThemeStyleboxOverride("normal", style);
        _echo.AddThemeFontSizeOverride("font_size", 28);
        _echo.AddThemeColorOverride("font_color", EchoColour(Magic600.Chrome.EchoColours.Text));
        AddChild(_echo);
    }

    private static Color EchoColour(string name)
    {
        var (c, alpha) = Magic600.Chrome.EchoColours.Of(name);
        return new Color((float)c.R, (float)c.G, (float)c.B, alpha);
    }

    private string EchoText() =>
        $"Input echo (route B check B1)\nkeys: {_presses}   last: {_lastPress}\nclicks: {_clicks}   last: {_lastClick}";

    /// <summary>Echoes and logs each key press (not a repeat) and mouse click (not the wheel) the window receives.</summary>
    public override void _Input(InputEvent @event)
    {
        FollowSolve();
        // K2 P4-09: a key or a button that was down when the window lost the focus is nobody's until it was let go once. A
        // button's release still goes on to the controls, but it clicks nothing.
        var let = false;
        if (!Counts(@event))
        {
            if (@event is InputEventKey)
            {
                GetViewport().SetInputAsHandled();
                return;
            }
            let = true;
        }
        _chrome?.SawInput(@event);
        // The second key of the session's group is the session's, before any meaning that the window has for it.
        // K2 P2: a letter or a digit with no view chosen is nobody's, and a held one acts once (Shell.Input.cs).
        if (@event is InputEventKey previewKey && (SecondKey(previewKey) || _chrome?.NobodyTakes(previewKey) == true
            || (_editor?.TextFocused != true && _chrome?.TakePreviewKey(previewKey) == true)))
        {
            GetViewport().SetInputAsHandled();
            return;
        }
        var qpc = _evidence != null && @event is InputEventKey { Pressed: true } ? _received : EventLog.Now();
        // K2 P2: the question about a solve holds the pointer as the menu does, so its buttons pick nothing under them.
        bool contextMenuOpen = _chrome?.Frame.OpenOverlay is Magic600.Chrome.ContextMenuOverlay or SolveQuestionSheet or QuestionSheet;
        bool menuPointer = _menuPointer = contextMenuOpen || _contextMenuPress;
        // A click that closes the menu on press belongs to the menu through release as well.
        if (@event is InputEventMouseButton { ButtonIndex: MouseButton.Left } left)
            _contextMenuPress = contextMenuOpen && left.Pressed;
        // K2 P2: until the open solve is drawn, the pointer is on the picture of the earlier one and picks nothing there.
        // It is asked once: the answer for a release forgets the press.
        bool earlier = !OfOpenSolve(@event);
        menuPointer |= earlier;
        menuPointer |= let;
        // K2 P2: a press that did not go down in a view is not the view's, wherever it goes and ends.
        menuPointer |= RoutePointer(@event, let);
        FollowGripInput(@event, menuPointer);
        // ADR-D03 D18 (ADR-D01.58; D03-E-07): a left press on a sticker of the selected piece carries that sticker's
        // typed reference out of the view. The camera and the pan take no part in that press, and its release is the
        // drop: it is no click, and it stays unhandled so the control under the pointer takes the drop.
        var carried = D02.ShellJumble.On && _session && !menuPointer && FollowViewDrag(@event);
        // Owner, 1 December 2026: right-drag rotates in 4D, left-drag in 3D, Ctrl+left-drag pans the view under the
        // press and Ctrl+right-drag is unbound; the release of a drag, a pan's included, is no click.
        var beforeTurns = _camera.Turns;
        bool furtherBlocked = contextMenuOpen || _contextMenuPress || earlier || let || _chrome?.Frame.OpenOverlay != null;
        var further = !carried && FollowFurther(@event, furtherBlocked);
        var turned = !carried && D02.ShellJumble.On && (Turn(@event) | Pan(@event));
        turned |= further;
        if (_camera.Turns > beforeTurns)
        {
            _log?.Steps("camera_turn", qpc);
        }
        if (turned)
        {
            GetViewport().SetInputAsHandled();
        }
        // ADR-D02 B17: a click (a release that did not turn the camera) picks in the view under it; the pointer hovers.
        if (D02.ShellJumble.On && _session && !menuPointer)
        {
            switch (@event)
            {
                case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when !turned && !carried:
                    if (SurfacePoint(up.Position) is { } at)
                    {
                        if (GripClick(up, at)) GetViewport().SetInputAsHandled();
                        else D02.ShellPick.Click(at.X, at.Y, ViewAt(up.Position));
                    }
                    break;
                case InputEventMouseButton { ButtonIndex: MouseButton.Right, Pressed: false } right when !turned:
                    if (_chrome is { } menuChrome && menuChrome.Frame.OpenOverlay == null && SurfacePoint(right.Position) != null)
                    {
                        menuChrome.OpenContextMenu(right.Position);
                        GetViewport().SetInputAsHandled();
                    }
                    break;
                case InputEventMouseMotion move:
                    D02.ShellPick.Point(SurfacePoint(move.Position));
                    break;
            }
        }
        if (@event is InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false }) _gripPress = null;
        // The wheel zooms the view under the pointer (owner, 26 November 2026); it takes no focus.
        if (D02.ShellJumble.On && D02.ShellJumble.Zoom.Follow(@event, ViewAt))
        {
            GetViewport().SetInputAsHandled();
        }
        if (@event is InputEventKey turn)
        {
            // One router decides (A5): a key the chrome takes never reaches the session, and a key that goes to the
            // session's router never reaches the chrome.
            if (_chrome is not { } chrome)
            {
                if (Sliced(turn)) GetViewport().SetInputAsHandled(); else Turn(turn, qpc);
            }
            else if (!chrome.Takes(turn))
            {
                // Enter that makes no turn in Local is the focused button's, which needs its release as well.
                var button = turn is { Keycode: Key.Enter or Key.KpEnter, CtrlPressed: false, AltPressed: false, ShiftPressed: false, MetaPressed: false }
                    && GetViewport().GuiGetFocusOwner() is BaseButton;
                if (Sliced(turn)) GetViewport().SetInputAsHandled(); else if (!button || !turn.Pressed) Turn(turn, qpc);
                // The editor's code field keeps the keys its text focus takes (the router routes by that focus).
                if (!button && _session && KeyChord.Code(turn.PhysicalKeycode) is not null && _editor?.TextFocused != true)
                {
                    GetViewport().SetInputAsHandled();
                }
            }
        }
        if (_echo is not { } echo)
        {
            return;
        }
        switch (@event)
        {
            case InputEventKey { Pressed: true, Echo: false } key:
                var label = OS.GetKeycodeString(key.Keycode);
                if (string.IsNullOrEmpty(label))
                {
                    label = OS.GetKeycodeString(key.PhysicalKeycode);
                }
                _input?.Press(qpc, (long)key.Keycode, label);
                _presses++;
                _lastPress = label;
                break;
            case InputEventMouseButton { Pressed: true } click when click.ButtonIndex is not (MouseButton.WheelUp
                or MouseButton.WheelDown or MouseButton.WheelLeft or MouseButton.WheelRight):
                var x = (long)click.Position.X;
                var y = (long)click.Position.Y;
                _input?.Click(qpc, (long)click.ButtonIndex, x, y);
                _clicks++;
                _lastClick = $"{click.ButtonIndex} at ({x}, {y})";
                break;
            default:
                return;
        }
        echo.Text = EchoText();
    }

    // K2 P4-09: what is down, and what the window has let go of.
    private readonly Magic600.Chrome.HeldInput _held = new();

    private bool Counts(InputEvent input) => input switch
    {
        InputEventKey key => _held.Counts((long)key.PhysicalKeycode, key.Pressed, key.Echo),
        InputEventMouseButton button => _held.Counts(Magic600.Chrome.HeldInput.Button((long)button.ButtonIndex), button.Pressed, false),
        _ => true,
    };

    /// <summary>K2 P4-09: ends every gesture of the pointer in the views where it stands. The release that follows is no
    /// click, no menu and no drop.</summary>
    private void EndGestures()
    {
        _held.LetGoOfPointer();
        _chrome?.Routes.EndDrag();
        _gripPress = null;
        _contextMenuPress = false;
        _camera.LetGo();
        D02.ShellLocal.Own.LetGo();
        D02.ShellJumble.Pan.LetGo();
        _further.LetGo();
        if (_viewDrag.Release() && GetViewport().GuiIsDragging()) GetViewport().GuiCancelDrag();
    }

    /// <summary>
    /// K2 P4-09: puts a view back to its opening picture at once: the 4D rotation, the 3D spin, the zoom and the pan. The
    /// clicks on the picture that is left pick nothing. The selection, the link and everything of the solve stay. Answers
    /// whether the other view turned with it, as linked views do.
    /// </summary>
    internal bool ResetView(string view)
    {
        var local = view == Magic600.Chrome.ViewPresets.Local;
        var core = local ? HostLibrary.Local : HostLibrary.View;
        var camera = local ? D02.ShellLocal.Camera(_camera) : _camera;
        EndGestures();
        camera.Reset();
        D02.ShellJumble.Zoom.Reset(core);
        D02.ShellJumble.Pan.Reset(core);
        if (local) D02.ShellLocal.Plan.Go(null);
        D02.ShellPick.DropClicks();
        return _localOpen && D02.ShellLocal.Linked;
    }

    /// <summary>K2 P4-09: the window lost the focus. Every held key and every gesture ends and sends nothing; the session's
    /// router lets its keys go as well, for their releases never arrive.</summary>
    private void LetGo()
    {
        _downs?.Clear();
        _group.Forget();
        EndGestures();
        _held.LetGo();
        if (GetViewport().GuiIsDragging()) GetViewport().GuiCancelDrag();
        _chrome?.LetGo();
        if (_session && _hostLibrary is { } library) library.FocusLost(_host);
    }

    /// <summary>The Global opening, or the whole window without the frame, in the window's pixels.</summary>
    private bool InOpening(Vector2 point) =>
        (_chrome is { } framed ? framed.Opening() : new Rect2I(Vector2I.Zero, DisplayServer.WindowGetSize()))
            .HasPoint(new Vector2I((int)point.X, (int)point.Y));

    /// <summary>
    /// ADR-D01.40/.41: a drag that starts in Global's opening or in Local's drawn opening turns the rotation that view
    /// draws from. Linked (the default) both views draw from the one camera, so a drag in either turns both together;
    /// unlinked, a drag in Local turns only Local's own rotation and a drag in Global only Global's. Each camera keeps
    /// the three-pixel rule, so a click in either view still picks.
    /// </summary>
    private bool Turn(InputEvent input)
    {
        if (_menuPointer)
        {
            return false;
        }
        if (_further.Owned) return false;
        if (D02.ShellLocal.Linked)
        {
            return _camera.Follow(input, point => InOpening(point) || InLocal(point));
        }
        var global = _camera.Follow(input, InOpening);
        var local = D02.ShellLocal.Own.Follow(input, InLocal);
        return global || local;
    }

    private readonly Magic600.Chrome.ViewDrag _viewDrag = new();

    /// <summary>
    /// ADR-D03 D18 (ADR-D01.58; D03-E-07): follows a left press that starts on a sticker of the selected piece. The
    /// sticker is the hover pick at the press's own pixel, once it has returned; with no pick there, or another piece's,
    /// the press is the camera's. Past the camera's three pixels the frame starts a drag that carries the sticker's
    /// typed reference (<see cref="Magic600.Chrome.ScriptDrag.Carry"/>). Answers true for an event that belongs to
    /// the reference drag. Before the chrome exists it answers false for every press, so a click still selects.
    /// </summary>
    private bool FollowViewDrag(InputEvent input)
    {
        switch (input)
        {
            case InputEventMouseButton { ButtonIndex: MouseButton.Left } button:
                if (!button.Pressed) return _viewDrag.Release();
                // With no chrome there is no frame to start the drag from, so the press stays the click's.
                if (_chrome is null) return false;
                // The outside review's B-7: under an open overlay (the command finder, a card) the press is the
                // overlay's, as a grip's click is (CanClickGrip). It arms no drag out of the view beneath it.
                if (_chrome.Frame.OpenOverlay != null) return false;
                var pressed = SurfacePoint(button.Position) is { } at ? D02.ShellPick.HoverAt(at) : null;
                // The outside review's B-6: the hover in hand names a sticker for this press only when its frame drew
                // the revision adopted now, in the view under the press. After a twist the pixel may show another
                // piece until a later hover returns, and the press is the camera's until then.
                if (pressed is not null && (pressed.Revision != _adoptedRevision || pressed.View != ViewAt(button.Position))) pressed = null;
                return _viewDrag.Press(Magic600.Chrome.ViewDrag.Reference(D02.ShellPick.Selection?.Piece, pressed?.Piece, pressed?.Sticker),
                    button.CtrlPressed, button.Position.X, button.Position.Y);
            case InputEventMouseMotion motion when _viewDrag.Holds && (motion.ButtonMask & MouseButtonMask.Left) != 0:
                if (_viewDrag.Move(motion.Position.X, motion.Position.Y) is { } reference && _chrome is { } chrome)
                    Magic600.Chrome.ScriptDrag.Carry(chrome.Frame, reference);
                return true;
        }
        return false;
    }

    /// <summary>
    /// The owner's item of 1 December 2026: a Ctrl+left drag pans the view under the press (Global or Local) inside its
    /// pane, clamped by its pane and its zoom (<see cref="D02.ShellPan"/>).
    /// </summary>
    private bool Pan(InputEvent input) =>
        !_menuPointer && !_further.Owned && D02.ShellJumble.Pan.Follow(input, ViewAt, PaneSize, D02.ShellJumble.Zoom.Factor);

    /// <summary>A view's pane in window pixels: Global's opening, or Local's drawn opening.</summary>
    private Vector2 PaneSize(ulong view)
    {
        var size = _chrome is not { } framed ? DisplayServer.WindowGetSize()
            : view == HostLibrary.Local ? framed.LocalOpening().Size : framed.Opening().Size;
        return new Vector2(size.X, size.Y);
    }

    /// <summary>A window point in Local's drawn opening (through the pane layout's hit), outside Global's.</summary>
    // SA2_MIN_TEXTURE_PX of renderer/core/include/sa2_interop.h.
    private const int CoreMinTexture = 128;

    private bool InLocal(Vector2 point) => _localOpen && ViewAt(point) == HostLibrary.Local;

    /// <summary>ADR-D02 B17: a window point in a drawn view as a pixel of the core's surface, or none.</summary>
    private (uint X, uint Y)? SurfacePoint(Vector2 point)
    {
        if (ViewAt(point) is null)
        {
            return null;
        }
        var x = (int)point.X - _area.Position.X;
        var y = (int)point.Y - _area.Position.Y;
        return x >= 0 && y >= 0 && x < _area.Size.X && y < _area.Size.Y ? ((uint)x, (uint)y) : null;
    }

    /// <summary>
    /// The drawn view under a window point: Global in its opening, Local in its drawn opening (B18c, through the pane
    /// layout's hit), else none.
    /// </summary>
    private ulong? ViewAt(Vector2 point)
    {
        if (_menuPointer)
        {
            return null;
        }
        if (InOpening(point))
        {
            return HostLibrary.View;
        }
        if (_layout is { } layout && Magic600.Chrome.ViewPanes.Hit(layout, (int)point.X, (int)point.Y) is { View: "Local" })
        {
            return HostLibrary.Local;
        }
        return null;
    }

    /// <summary>
    /// ADR-D02 B18c: opens Local with local-view.json's shape (through <see cref="D02.ShellShape.Set"/>, so the wheel
    /// scales Local's own zoom), orthographic and spread, hidden until a cap is named.
    /// </summary>
    private void OpenLocal(HostLibrary library)
    {
        var shape = D02.ShellLocal.Read(D02.ShellLocal.ShapePath());
        Require(library, "m6h_open_local", library.OpenLocal(_host));
        _localOpen = true;
        Require(library, "m6h_set_view_visible", library.SetViewVisible(_host, HostLibrary.Local, false));
        Require(library, "m6h_set_view_shape", D02.ShellShape.Set(library, _host, HostLibrary.Local, D02.ShellLocal.ViewShape(shape, 1)));
        Require(library, "m6h_set_view_focus", library.SetViewFocus(_host, HostLibrary.Local, shape.Projection, HostLibrary.FocusNone,
            -1, shape.Spread));
        _localShape = shape;
    }

    private D02.ShellLocal.Shape? _localShape;

    /// <summary>
    /// ADR-D02 B18c: follows the named cap. Local is focused on it (its pole centred, only its turning region drawn) and
    /// shown, and the chrome opens Local's slot. Until a cap is named Local draws the default cap 0 (owner, 26 November
    /// 2026: Local is never empty); only with no state bound is Local hidden behind its empty sentence.
    /// B17 (ADR-D01.41): a later selection re-frames Local on its sticker's cell while auto-framing is on.
    /// </summary>
    private void FollowLocalCap(HostLibrary library)
    {
        if (!_localOpen || _localShape is not { } shape)
        {
            return;
        }
        int? cap = D02.ShellLocal.Frame(_chrome?.Jumble?.Naming.Named);
        // ADR-D01's view.local: a hidden Local keeps its cap and the shared camera; the host stops drawing it.
        var hidden = _chrome?.Frame.LocalHide.Hidden == true;
        _chrome?.LocalLine(hidden ? HiddenLocalWords : D02.ShellRaw.Line(cap) ?? D02.ShellLocal.Plan.Words);
        _chrome?.SliceLine(!hidden && _session && D02.ShellLocal.Plan.Jumble && !D02.ShellRaw.On ? D02.ShellSlice.Line(cap, _chrome?.Jumble?.Naming.Named != null) : null);
        if (cap == _localCap && _localRaw == D02.ShellRaw.Focus && hidden == _localHidden)
        {
            return;
        }
        _localCap = cap;
        _localRaw = D02.ShellRaw.Focus;
        _localHidden = hidden;
        var cell = cap is int c and >= 0 and < 600 ? (uint)c : HostLibrary.FocusNone;
        // ADR-D02 B21: the raw view draws Local's stereographic chart from the pole, clipped at its h.
        var (projection, focusCos) = D02.ShellRaw.Focus is double h && cell != HostLibrary.FocusNone
            ? (HostLibrary.ProjectionStereographic, (float)h)
            : (shape.Projection, cell == HostLibrary.FocusNone ? -1 : D02.ShellLocal.FocusCos);
        Require(library, "m6h_set_view_focus", library.SetViewFocus(_host, HostLibrary.Local, projection, cell, focusCos, shape.Spread));
        Require(library, "m6h_set_view_visible", library.SetViewVisible(_host, HostLibrary.Local, cell != HostLibrary.FocusNone && !hidden));
        D02.ShellPick.ViewMoved();
        if (_chrome is { } chrome)
        {
            chrome.Frame.LocalOpeningShown = cell != HostLibrary.FocusNone;
        }
    }

    /// <summary>
    /// ADR-D02 B18c: the surface's window rectangle and the pane layout for the openings: Global's alone, or the
    /// bounding box of Global's and Local's while Local is drawn.
    /// </summary>
    private (Rect2I Area, Magic600.Chrome.PaneLayout? Layout) Openings(Rect2I global)
    {
        if (!_localOpen || _chrome is not { } chrome || global.Size.X <= 0 || global.Size.Y <= 0)
        {
            return (global, null);
        }
        var local = chrome.LocalOpening();
        if (local.Size.X <= 0 || local.Size.Y <= 0)
        {
            return (global, null);
        }
        try
        {
            var layout = Magic600.Chrome.ViewPanes.Layout(new[]
            {
                new Magic600.Chrome.PaneSpec("Global", new Magic600.Chrome.PaneRect(global.Position.X, global.Position.Y, global.Size.X, global.Size.Y)),
                new Magic600.Chrome.PaneSpec("Local", new Magic600.Chrome.PaneRect(local.Position.X, local.Position.Y, local.Size.X, local.Size.Y)),
            });
            var s = layout.Surface;
            return (new Rect2I(s.X, s.Y, s.Width, s.Height), layout);
        }
        catch (ArgumentException)
        {
            return (global, null);
        }
    }

    /// <summary>
    /// ADR-D02 B18c: sets the host's pane table for the layout the surface now has: Global in pane 0 and Local in pane
    /// 1, or no pane (one-view frames) while Local is not drawn. Called once the surface has its new rectangle and
    /// viewport, so the panes lie inside it.
    /// </summary>
    // ADR-D02 B20: the cut slice's held keys (the split, the turn preview), after the router gave the key to the
    // session and never while the editor's text field has focus.
    private bool Sliced(InputEventKey key) => D02.ShellJumble.On && _session && _hostLibrary is { } library
        && (!key.Pressed || (_editor?.TextFocused != true && _chrome?.Frame.OpenOverlay == null
            && GetViewport().GuiGetFocusOwner() is not (LineEdit or TextEdit)))
        && (D02.ShellSlice.Follow(key, library, _host, _adoptedRevision) || D02.ShellRaw.Follow(key));

    private void SetPanes(HostLibrary library, Rect2I global, Magic600.Chrome.PaneLayout? layout)
    {
        var local = layout is null ? default : _chrome!.LocalOpening();
        var globalPane = layout is null && previewPanes.Length == 0 && pastPane is null && ownPane is null ? default : global;
        if (_paned == (globalPane, local) && _panedSplit == D02.ShellSlice.Split && _panedRaw == D02.ShellRaw.PaneKey
            && _panedPast == pastPane && _panedOwn == ownPane && panedPreview.SequenceEqual(previewPanes))
        {
            if (previewWaits) SetPreviewPanes(library, previewFirst);
            if (pastWaits) SetPastPane(library, pastFirst);
            return;
        }
        Require(library, "m6h_clear_pane", library.ClearPane(_host, 0));
        Require(library, "m6h_clear_pane", library.ClearPane(_host, 1));
        Require(library, "m6h_clear_pane", library.ClearPane(_host, 2));
        if (previewPanes.Length > 0 || panedPreview.Length > 0 || pastPane is not null || _panedPast is not null
            || ownPane is not null || _panedOwn is not null)
            Require(library, "m6h_clear_pane", library.ClearPane(_host, 3));
        uint nextPane = 1;
        if (layout is not null)
        {
            // B17: Global's pane draws with style slot 1. ADR-D02 B20: Local draws its cut slice with slot 2, or, while
            // the split key is held, as two linked copies of the one view, the outside layer (slot 2) and the inside
            // layer (slot 3) side by side (D02.ShellStyle sets the three slots).
            var g = layout.Panes[0].Rect;
            Require(library, "m6h_set_pane", library.SetPane(_host, 0, HostLibrary.View, g.X, g.Y, (uint)g.Width, (uint)g.Height, 1));
            // ADR-D02 B21: the raw view draws Local's chart with slot 2 and, with the antipode, the antipode chart beside it.
            var raw = D02.ShellRaw.On ? D02.ShellRaw.Panes(layout.Panes[1]) : null;
            var copies = D02.ShellSlice.Panes(layout.Panes[1]);
            if (raw is not null)
            {
                copies = Array.Empty<Magic600.Chrome.SlicePane>();
            }
            for (var i = 0; i < copies.Count; i++)
            {
                var r = copies[i].Pane.Rect;
                var slot = copies[i].Layer == Magic600.Chrome.SliceLayer.Inside ? 3u : 2u;
                Require(library, "m6h_set_pane", library.SetPane(_host, (uint)i + 1, HostLibrary.Local, r.X, r.Y, (uint)r.Width, (uint)r.Height, slot));
            }
            for (var i = 0; raw is not null && i < raw.Count; i++)
            {
                var r = raw[i].Pane.Rect;
                Require(library, "m6h_set_pane", library.SetPane(_host, (uint)i + 1, HostLibrary.Local, r.X, r.Y, (uint)r.Width, (uint)r.Height, 2));
                if (raw[i].Antipode)
                {
                    Require(library, "m6h_set_pane_flags", library.SetPaneFlags(_host, (uint)i + 1, HostLibrary.PaneAntipode));
                }
            }
            var first = raw is null ? copies[0].Pane.Rect : raw[0].Pane.Rect;
            nextPane += (uint)(raw?.Count ?? copies.Count);
            var aspect = first.Height > 0 ? (double)first.Width / first.Height : 1;
            if (_localShape is { } shape)
            {
                Require(library, "m6h_set_view_shape", D02.ShellShape.Set(library, _host, HostLibrary.Local, D02.ShellLocal.ViewShape(shape, aspect, raw != null)));
                Require(library, "m6h_set_view_shape", D02.ShellShape.ApplyZoom(library, _host, HostLibrary.Local, D02.ShellJumble.Zoom.Factor(HostLibrary.Local)));
                D02.ShellPick.ViewMoved();
            }
        }
        else if (previewPanes.Length > 0 || pastPane is not null || ownPane is not null)
        {
            var g = global.Position - _area.Position;
            Require(library, "m6h_set_pane", library.SetPane(_host, 0, HostLibrary.View, g.X, g.Y, (uint)global.Size.X, (uint)global.Size.Y, 1));
        }
        SetPreviewPanes(library, nextPane);
        SetPastPane(library, nextPane + (uint)previewPanes.Length);
        SetOwnPane(library, nextPane + (uint)previewPanes.Length + (pastPane is null ? 0u : 1u));
        _paned = (globalPane, local);
        _panedSplit = D02.ShellSlice.Split;
        _panedRaw = D02.ShellRaw.PaneKey;
        _layout = layout;
    }

    /// <summary>
    /// A rotation's layout spin as a view camera, as Look Lab's LocalShape.Frame takes it (column-major as it lies):
    /// Local's camera, and Global's on a Hopf layout.
    /// </summary>
    private static float[] SpinOf(D02.ShellCamera camera)
    {
        var m = new float[16];
        for (var i = 0; i < 16; i++)
        {
            m[i] = (float)camera.Spin[i];
        }
        return m;
    }

    /// <summary>
    /// Follows the foreground: the logs count it lost once the window had it and lost it, or if it never had it.
    /// </summary>
    private void FollowFocus()
    {
        var focused = DisplayServer.WindowIsFocused();
        if (focused)
        {
            _hadFocus = true;
        }
        else if (_hadFocus)
        {
            _log?.LostForeground();
            _input?.LostForeground();
        }
    }

    private int? _gripPress;

    public override void _Notification(int what)
    {
        // D02-CU-01: once the close has begun, the control's worker owns the host; nothing here touches it.
        if (_closeBegun)
        {
            return;
        }
        // ADR-D01.55: focus loss or closing settles the motion and releases held keys; then the grip's own handling. A
        // press that was finished before and only waited for a turn is sent; a key that is only held sends nothing.
        if ((what == (int)NotificationWMWindowFocusOut || what == (int)NotificationWMCloseRequest) && D02.ShellJumble.On)
        {
            var dropped = D02.ShellMotion.Keys.DropUnfinished();
            FlushMotion();
            D02.ShellMotion.Keys.ReleaseHeldKeys();
            GivenBack(dropped, Magic600.Chrome.MotionQueue.Unfinished);
        }
        if (what == NotificationWMWindowFocusOut) LetGo();
        // The second window's editor may have had the front, so the whole program's loss of it counts too.
        if (what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut) ShellAdapters.Services.LeavesFront();
        if (what == (int)NotificationWMCloseRequest && !GetTree().AutoAcceptQuit)
        {
            _unitClose = TakeUnitExternalClose();
            // Outside the window procedure that delivered the request, so the window can leave the screen at once.
            Callable.From(BeginClose).CallDeferred();
            return;
        }
        if (!D02.ShellJumble.On || !_session) return;
        if (what == NotificationWMWindowFocusOut) D02.ShellGrip.FocusLost();
        if (what == NotificationWMWindowFocusOut) D02.ShellSlice.FocusLost();
        if (what == NotificationWMMouseExit)
        {
            D02.ShellPick.Point(null);
            D02.ShellGrip.CancelGesture();
        }
    }

    private bool CanClickGrip() => _session && _chrome?.Frame.OpenOverlay == null && !_menuPointer &&
        _editor?.TextFocused != true && !D02.ShellExplore.State.On;

    private void FollowGripInput(InputEvent input, bool menuPointer)
    {
        if (!D02.ShellJumble.On || !D02.ShellGrip.Model.Ready) return;
        if (input is InputEventKey key) D02.ShellGrip.Follow(key);
        if (input is InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } down)
        {
            D02.ShellGrip.CancelGesture();
            _gripPress = down.CtrlPressed && D02.ShellGrip.Held && !menuPointer && CanClickGrip() &&
                SurfacePoint(down.Position) != null ? D02.ShellGrip.Gesture : null;
        }
        if (input is InputEventMouseMotion && menuPointer) D02.ShellPick.Point(null);
    }

    private bool GripClick(InputEventMouseButton up, (uint X, uint Y) at)
    {
        if (_gripPress is not int press || press != D02.ShellGrip.Gesture || !up.CtrlPressed || !CanClickGrip()) return false;
        var revision = _adoptedRevision;
        var qpc = _evidence == null ? EventLog.Now() : _received;
        var view = ViewAt(up.Position);
        // K2 P4-02: the click is the press. Its pick is answered some frames later, so what the solver saw is taken now, and a
        // click that is too old by then turns nothing and says so.
        if (_hostLibrary is not { } library) return true;
        if (library.KeyFacts(_host, out var facts) != HostLibrary.Ok)
        {
            NoFacts(library, false);
            return true;
        }
        D02.ShellPick.GripClick(at.X, at.Y, pick =>
        {
            if (press != D02.ShellGrip.Gesture || !CanClickGrip())
            {
                RefuseClick(view, Magic600.Chrome.Presses.GripMoved, qpc);
                return true;
            }
            if (revision != _adoptedRevision)
            {
                RefuseClick(view, Magic600.Chrome.Presses.TurnMoved, qpc);
                return true;
            }
            if (!D02.ShellGrip.ClickHits(pick, revision)) return false;
            // The release goes the way of its press: behind a turn that still runs both wait, and neither goes first.
            Turn(new InputEventKey { Keycode = Key.J, PhysicalKeycode = Key.J, Pressed = true }, qpc, facts);
            Turn(new InputEventKey { Keycode = Key.J, PhysicalKeycode = Key.J, Pressed = false }, qpc);
            return true;
        }, view);
        return true;
    }

    private Magic600.Chrome.CoreView GlobalProjection(float[] opening, double aspect)
    {
        var shape = _globalShape ?? opening;
        // The chain's camera as the core is sent it: the spin after Q (owner, 1 December 2026); a Hopf chart draws
        // from the spin itself.
        var q = D02.ShellHopf.Drawn == D02.ShellHopf.Chain ? _camera.Chain() : _camera.Q;
        return new(q, shape[0], shape[1], shape[2], D02.ShellShape.SentZoom(HostLibrary.View) ?? shape[3],
            aspect, _globalProjection == HostLibrary.ProjectionOrthographic);
    }

    // ADR-D03 C2: the chart Global draws now (none on the chain), read once from the ring file the layout came from; a
    // file that cannot be read places no anchor under the chart.
    private Magic600.Chrome.HopfChart? _hopfChart;
    private bool _hopfChartFailed;

    private Magic600.Chrome.CoreView? WithHopfChart(Magic600.Chrome.CoreView view, Magic600.Chrome.CorePlaces places)
    {
        if (D02.ShellHopf.Drawn == D02.ShellHopf.Chain) return view;
        if (_hopfChart is null && !_hopfChartFailed)
        {
            try { _hopfChart = Magic600.Chrome.HopfChart.Load(D02.ShellHopf.RingsPath()); }
            catch (Exception error) when (error is System.IO.IOException or UnauthorizedAccessException or JsonException or System.IO.InvalidDataException)
            {
                _hopfChartFailed = true;
                Magic600.Chrome.Safe.Report(error);
            }
        }
        return _hopfChart is { } chart
            ? view with { Chart = chart.For(places, D02.ShellHopf.Drawn == D02.ShellHopf.Sheet, Transposed(_camera.Spin)) } : null;
    }

    private Magic600.Chrome.CoreView? LocalProjection(Magic600.Chrome.CorePlaces places, double aspect)
    {
        if (_localShape is not { } shape || _localCap is not int cap || cap is < 0 or >= 600) return null;
        // Local's column-major spin is transposed for the row-major anchor path.
        var (cell, sticker) = Magic600.Chrome.RawView.Shrinks(D02.ShellRaw.On, shape.Gap, shape.StickerShrink);
        return new(Transposed(D02.ShellLocal.Camera(_camera).Spin), cell, sticker, shape.D4,
            D02.ShellShape.SentZoom(HostLibrary.Local) ?? 1, aspect, shape.Projection == HostLibrary.ProjectionOrthographic,
            places.CellCentre(cap), D02.ShellLocal.FocusCos, shape.Spread);
    }

    /// <summary>
    /// The owner's pan: a view's anchor projection moved by the pan the core draws the view with (as last sent), as a
    /// share of the pane the anchors are placed in (width and height in window pixels, which are the core's target
    /// pixels), so an anchor stays on its point of the picture. With no pan the projection is unchanged.
    /// </summary>
    private Magic600.Chrome.CoreView Panned(Magic600.Chrome.CoreView view, ulong id, double width, double height) =>
        _panSent.TryGetValue(id, out var pan) && pan != (0, 0) && width > 0 && height > 0
            ? view with { PanX = pan.X / width, PanY = pan.Y / height } : view;

    /// <summary>
    /// The owner's pan (1 December 2026): sends a view's offset (D02.ShellPan), rounded to whole pixels and kept within
    /// <see cref="HostLibrary.ViewPanMax"/>, when it differs from the one last sent, so the core moves the view's
    /// picture inside its pane (ABI 11) and a pick follows it. Local is sent only while it is open; the host refuses a
    /// view that is not. The pan is view-only: it never reaches the session, the labels or the command log.
    /// </summary>
    private void SendPan(HostLibrary library, ulong view)
    {
        if (view == HostLibrary.Local && !_localOpen)
        {
            _panSent.Remove(view);
            return;
        }
        var offset = D02.ShellJumble.Pan.Offset(view);
        (int X, int Y) pan = (Math.Clamp((int)Math.Round(offset.X), -HostLibrary.ViewPanMax, HostLibrary.ViewPanMax),
            Math.Clamp((int)Math.Round(offset.Y), -HostLibrary.ViewPanMax, HostLibrary.ViewPanMax));
        if (_panSent.TryGetValue(view, out var sent) && sent == pan)
        {
            return;
        }
        Require(library, "m6h_set_view_pan", library.SetViewPan(_host, view, pan.X, pan.Y));
        _panSent[view] = pan;
        D02.ShellPick.ViewMoved();
    }

    private void WireGrip()
    {
        if (!D02.ShellJumble.On || !D02.ShellLocal.Plan.Jumble || !_session || _hostLibrary is not { } library || _chrome == null) return;
        var places = _chrome.Sample?.Places ?? Magic600.Chrome.CorePlaces.Load(System.Environment.GetEnvironmentVariable("M600_ASSETS")!);
        _globalShape ??= D02.ShellShape.Read(D02.ShellShape.OpeningPath());
        D02.ShellGrip.Connect(library, _host, places, () => _adoptedRevision, CanClickGrip, () => GripPanes(places), FollowSolve, WaitingFirst);
    }

    private IEnumerable<D02.ShellGrip.GripPane> GripPanes(Magic600.Chrome.CorePlaces places)
    {
        Rect2 Rect(Magic600.Chrome.PaneRect pane) => new(pane.X + _area.Position.X, pane.Y + _area.Position.Y, pane.Width, pane.Height);
        if (_chrome?.Opening() is { Size.X: > 0, Size.Y: > 0 } opening && _globalShape is { } shape)
        {
            var drawn = Magic600.Chrome.PuzzleMarks.DrawnGlobalRect(
                _layout is { } panes ? panes.Panes[0].Rect : null,
                _paned.Global is { Size.X: > 0, Size.Y: > 0 } pg ? new(pg.Position.X, pg.Position.Y, pg.Size.X, pg.Size.Y) : null,
                new(_area.Position.X, _area.Position.Y, _area.Size.X, _area.Size.Y),
                new(opening.Position.X, opening.Position.Y, opening.Size.X, opening.Size.Y));
            var rect = new Rect2(drawn.X, drawn.Y, drawn.Width, drawn.Height);
            var view = GlobalProjection(shape, (double)rect.Size.X / rect.Size.Y);
            if (D02.ShellHopf.Drawn != D02.ShellHopf.Chain)
                view = view with { Chart = D02.ShellGrip.Chart(D02.ShellHopf.Drawn, places, Transposed(_camera.Spin)) };
            yield return new("Global", rect, Panned(view, HostLibrary.View, rect.Size.X, rect.Size.Y));
        }
        if (_layout is not { } layout || !_localOpen || _chrome?.LocalOpening() is not { Size.X: > 0, Size.Y: > 0 }) yield break;
        var local = layout.Panes[1];
        if (D02.ShellRaw.On)
        {
            foreach (var raw in D02.ShellRaw.Panes(local))
            {
                var rect = Rect(raw.Pane.Rect);
                if (LocalProjection(places, (double)rect.Size.X / rect.Size.Y) is { } view)
                    yield return new(raw.Antipode ? "Local antipode" : "Local", rect,
                        Panned(view, HostLibrary.Local, rect.Size.X, rect.Size.Y) with { RawSign = raw.Antipode ? -1 : 1, FocusCos = raw.H });
            }
        }
        else
        {
            foreach (var slice in D02.ShellSlice.Panes(local))
            {
                var rect = Rect(slice.Pane.Rect);
                if (LocalProjection(places, (double)rect.Size.X / rect.Size.Y) is not { } projected) continue;
                var view = Panned(projected, HostLibrary.Local, rect.Size.X, rect.Size.Y);
                if (D02.ShellStyle.SliceSent)
                    view = view with { FocusCos = Math.Cos(slice.Shell.Max) - 1e-5, FocusCosMax = Math.Cos(slice.Shell.Min) + 1e-5 };
                yield return new(slice.Layer == Magic600.Chrome.SliceLayer.Inside ? "Local inside" : "Local", rect, view);
            }
        }
    }

    private void Require(HostLibrary library, string name, int code)
    {
        if (code != HostLibrary.Ok)
        {
            throw new InvalidOperationException($"{name} answered {code}: {library.LastError(_host)}");
        }
    }

    public override void _Process(double delta)
    {
        _evidence?.Evidence(1, _received = _dragged = 0);
        Note(Mark.Shell);
        _chrome?.FrameBegan();
        if (_uiFrames)
        {
            _nodesAtShell = Count(Performance.Monitor.ObjectNodeCount);
            _objectsAtShell = Count(Performance.Monitor.ObjectCount);
        }
        FollowSolve();
        FollowFocus();
        StepUnitWindow();
        if (_host == IntPtr.Zero || _hostLibrary is not { } library || _surface is not { } surface)
        {
            return;
        }
        // With the frame (A5) the core's surface lies under the Global view's opening and follows it once the opening
        // has kept one place for a few steps; without the frame it lies under the whole window. ADR-D02 B18c: while
        // Local is drawn, the surface covers the bounding box of both openings, and each is a pane of the frame.
        PollKeys(library);
        FollowLocalCap(library);
        TakeReceipts();
        FollowJobs(library);
        Note(Mark.Keys);
        var global = _chrome is { } framed ? framed.Opening() : new Rect2I(Vector2I.Zero, DisplayServer.WindowGetSize());
        repairPreview?.Tick();
        FollowSolve();
        var (area, layout) = Openings(global);
        (area, layout) = PreviewOpenings(global, area, layout);
        (area, layout) = PastOpenings(global, area, layout);
        (area, layout) = OwnOpenings(global, area, layout);
        _steady = area == _wanted ? _steady + 1 : 0;
        _wanted = area;
        // The core refuses a surface under SA2_MIN_TEXTURE_PX (sa2_interop.h) on a side: a smaller opening (a frame
        // still laying out) keeps the last surface instead of failing every frame.
        if (area != _area && area.Size.X >= CoreMinTexture && area.Size.Y >= CoreMinTexture && (_chrome is null || _steady >= 6))
        {
            if (area.Position != _area.Position)
            {
                surface.Move(area.Position.X, area.Position.Y);
            }
            var size = area.Size;
            if (size != _size)
            {
                surface.Resize((uint)size.X, (uint)size.Y);
                _log?.SwapChain(surface.SwapChain());
                if (_log is { } sized)
                {
                    // SF5 (27 Nov 2026): a "surface" row at each resize of the core's surface, with the Global footer's
                    // rows and their heights, so a resize a changing readout causes is counted and named (gate_row.py).
                    var at = EventLog.Now();
                    var rows = _chrome?.FooterRows() ?? new List<(string Name, float Height)>();
                    sized.Append(json =>
                    {
                        json.WriteString("t", "surface");
                        json.WriteNumber("qpc", at);
                        json.WriteNumber("w", size.X);
                        json.WriteNumber("h", size.Y);
                        json.WriteStartObject("footer");
                        foreach (var (name, height) in rows)
                        {
                            json.WriteNumber(name, Math.Round(height, 1));
                        }
                        json.WriteEndObject();
                    });
                }
                Require(library, "m6h_set_viewport", library.SetViewport(_host, (uint)size.X, (uint)size.Y));
                _size = size;
            }
            _area = area;
        }
        if (_localOpen && area == _area)
        {
            SetPanes(library, global, layout);
        }
        Note(Mark.Openings);
        // ADR-D02 B22 rest: a palette chart row switches Global's layout at the next step (ADR-D02.9).
        if (D02.ShellJumble.On && D02.ShellHopf.TakeRequest() is uint wanted && wanted != D02.ShellHopf.Drawn)
        {
            var took = library.SetViewLayout(_host, HostLibrary.View,
                wanted == D02.ShellHopf.Chain ? null : D02.ShellHopf.Layout(D02.ShellHopf.RingsPath(), wanted));
            if (took == HostLibrary.Ok)
            {
                _hopf = wanted == D02.ShellHopf.Rings;
                _camera.Dirty = true;
                D02.ShellHopf.Took(wanted);
            }
            else
            {
                GD.PushWarning($"ADR-D02 B22: m6h_set_view_layout answered {took}: {library.LastError(_host)}");
            }
        }
        var turning = D02.ShellLocal.Camera(_camera);
        if (D02.ShellJumble.On && (_camera.Dirty || turning.Dirty))
        {
            if (_camera.Dirty)
            {
                // Owner, 1 December 2026: the chain draws the left drag's 3D spin after the right drag's 4D rotation.
                var camera = _hopf ? SpinOf(_camera)
                    : D02.ShellHopf.Drawn == D02.ShellHopf.Chain ? _camera.ChainCamera() : _camera.ColumnMajor();
                Require(library, "m6h_set_camera", library.SetCamera(_host, camera));
                D02.ShellLocal.Sent(HostLibrary.View, camera);
            }
            // B18c: Local turns with its 3D spin, as Look Lab's Local does, the linked one unless Local is unlinked
            // (ADR-D01.41); the core turns the cap's pole to +w.
            if (_localOpen)
            {
                var spin = SpinOf(turning);
                Require(library, "m6h_set_view_camera", library.SetViewCamera(_host, HostLibrary.Local, spin));
                D02.ShellLocal.Sent(HostLibrary.Local, spin);
            }
            _camera.Dirty = false;
            turning.Dirty = false;
            D02.ShellPick.ViewMoved();
        }
        if (D02.ShellJumble.On)
        {
            var globalSize = _paned.Global.Size.X > 0 ? _paned.Global.Size : _size;
            if (globalSize.X > 0 && globalSize.Y > 0)
                Require(library, "m6h_set_view_shape", D02.ShellShape.RefitGlobal(library, _host,
                    (double)globalSize.X / globalSize.Y, D02.ShellJumble.Zoom.Factor(HostLibrary.View)));
            foreach (var view in D02.ShellJumble.Zoom.TakeDirty())
            {
                Require(library, "m6h_set_view_shape", D02.ShellShape.ApplyZoom(library, _host, view, D02.ShellJumble.Zoom.Factor(view)));
                D02.ShellPick.ViewMoved();
            }
            // The owner's pan (1 December 2026) follows each view's pane and zoom, and goes to the core when it changes
            // (SendPan, the core's ABI 11): the core moves the view's picture inside its pane.
            foreach (var view in new[] { HostLibrary.View, HostLibrary.Local })
            {
                D02.ShellJumble.Pan.Refit(view, PaneSize(view), D02.ShellJumble.Zoom.Factor(view));
                SendPan(library, view);
            }
            FollowOwnView(library);
            // ADR-D03 C23: the views' lines say the zoom the wheel asked for, and the limit's where it allows less.
            _chrome?.FollowViewLines();
        }
        // ADR-D02 B17: the selection and hover outlines, sent again for each revision a frame draws; a refusal (before
        // the first posed adoption) is retried at the next step.
        if (D02.ShellJumble.On && _session)
        {
            D02.ShellStyle.Apply(library, _host, _adoptedRevision, _boundRevision);
            // K2 P2: the marks of the open solve go to its own picture, not to the earlier one's that still stands.
            D02.ShellStatus.Apply(library, _host, Drawn ? _adoptedRevision : 0);
        }
        // ADR-D01.52 and .49/.5: the sticker colours and the scene look, sent again until the host takes them.
        if (D02.ShellJumble.On)
        {
            D02.ShellScene.Apply(library, _host);
        }
        Note(Mark.Apply);
        _submittedThisFrame = null;
        var submitted = EventLog.Now();
        var code = library.Frame(_host, out var frame);
        var returned = EventLog.Now();
        if (_log is { } tintLog && _tintAdoptedAt is long adoptedAt)
        {
            D02.ShellTint.Adopted(tintLog, _adoptedRevision, adoptedAt,
                code == HostLibrary.Ok && frame.EngineRevision == _adoptedRevision);
            _tintAdoptedAt = null;
        }
        if (code == HostLibrary.Ok)
        {
            _log?.Frame(frame, submitted, returned);
            _submittedThisFrame = frame.Sequence;
            _adoptedRevision = frame.EngineRevision;
            NoteUnitFrame(frame);
            _picture.Submitted(frame.EngineRevision, frame.PublicationRevision);
            _chrome?.Feed.Submitted(frame.Sequence, frame.EngineRevision, frame.PublicationRevision, frame.Held != 0);
            repairPreview?.Follow();
            FollowSolve();
            D02.ShellTurn.Framed(frame.EngineRevision);
            D02.ShellStatus.Framed(frame);
            // ADR-D02 B17: the clicks and hovers of this step ask the ID pass on the frame just submitted.
            if (D02.ShellJumble.On && _session && D02.ShellPick.Step(library, _host))
            {
                D02.ShellStyle.Invalidate();
            }
            if (_session && _firstSubmitted is null && frame.EngineRevision >= _openRevision
                && frame.PublicationRevision >= _openRevision)
            {
                _firstSubmitted = frame.Sequence;
            }
            if (_modules.Count > 0)
            {
                EachModule(module => module.OnFrame(frame, submitted));
            }
        }
        else if (code == HostLibrary.Unavailable)
        {
            FollowRecovery(library);
        }
        else
        {
            GD.PushWarning($"frame: {code}: {library.LastError(_host)}");
        }
        Note(Mark.Frame);
        int count;
        do
        {
            if (library.ReadPresented(_host, _presented, out count) != HostLibrary.Ok)
            {
                break;
            }
            for (var i = 0; i < count; i++)
            {
                _log?.Presented(_presented[i]);
                if (_modules.Count > 0)
                {
                    var row = _presented[i];
                    EachModule(module => module.OnPresented(row));
                }
                _shownRevision = Math.Max(_shownRevision, _presented[i].EngineRevision);
                Confirmed(_presented[i].Sequence);
                if (_firstShown is null && _firstSubmitted is { } first && _presented[i].Sequence >= first)
                {
                    _deviceEpoch = _presented[i].DeviceEpoch;
                    _firstShown = (_presented[i].Sequence, _presented[i].DisplayQpc);
                    if (_exitAtFirstFrame)
                    {
                        GetTree().Quit();
                    }
                }
            }
        } while (count == _presented.Length);
        Note(Mark.Presented);
        // SF3 (27 Nov 2026): the chrome's Describe at a newly shown revision, as a "steps" row when it took over 1 ms.
        var describing = EventLog.Now();
        _chrome?.Shown(_shownRevision);
        if (_log is { } shownLog && EventLog.Now() - describing > System.Diagnostics.Stopwatch.Frequency / 1000)
        {
            shownLog.Steps("shown", describing, ("describe", describing, EventLog.Now()));
        }
        Note(Mark.Shown);
        // ADR-D02 B5: at each newly adopted revision, the sample state whose digests equal the head's binds. It follows
        // the revision a submitted frame drew, not the one confirmed on screen: a window behind the owner's presents
        // nothing, and the facts must still follow the session (checkpoint C1). K2 P2: a frame of the solve that was left
        // binds nothing for the one that is open.
        if (Drawn)
        if (D02.ShellJumble.On && _session && _adoptedRevision != _boundRevision)
        {
            // K2 P2: the first head after a switch of the solve. The frame may have opened with no session to grip in.
            if (_boundRevision is null && ShellAdapters.Lifecycle.Durable)
            {
                WireGrip();
            }
            // The grip's report ends the keys on their way: after one that opened another solve this head is not its.
            _boundRevision = Drawn ? _adoptedRevision : null;
            var asking = EventLog.Now();
            string? digests = library.StateDigest(_host) == HostLibrary.Ok ? library.Answer(_host) : null;
            // StateDigest reads the engine head. A queued key may have advanced it past the just-adopted frame.
            bool read = digests != null && library.PreviewReport(_host) == HostLibrary.Ok;
            if (read)
            {
                using var report = JsonDocument.Parse(library.Answer(_host));
                read = report.RootElement.GetProperty("head_revision").GetUInt64() == _adoptedRevision;
            }
            var digested = EventLog.Now();
            var parts = _log != null ? new List<(string Name, long From, long To)>() : null;
            D02.ShellJumble.BindParts = parts;
            if (parts != null)
            {
                Queue("before");
                D02.ShellJumble.PartEnded = Queue;
            }
            try
            {
                if (read)
                {
                    D02.ShellJumble.Bind(digests!, (long)_adoptedRevision);
                    // K2 P2: a solve of the other puzzle is open, or this one changed its puzzle: Local, the pick keys and
                    // the grip follow the head's. Sample data stays on the puzzle it was started with.
                    if (!ShellChrome.SampleOn && D02.ShellLocal.Runs(D02.ShellJumble.Feed.State.Mode))
                    {
                        D02.ShellGrip.Drop();
                        WireGrip();
                    }
                }
                else
                {
                    D02.ShellJumble.Unknown((long)_adoptedRevision);
                }
            }
            finally
            {
                D02.ShellJumble.BindParts = null;
                D02.ShellJumble.PartEnded = null;
            }
            // SF (27 Nov 2026): the bind's steps at a newly adopted revision, only while the event log is on; SF3: with
            // its parts (feed, chip, totals, style, capmap, nu, tint, cards, inspect) between the two totals.
            if (_log is { } log && parts != null)
            {
                var bound = EventLog.Now();
                // A part that ran more than once in the bind is written once, with its summed time.
                var summed = new List<(string Name, long From, long To)> { ("state_digest", asking, digested) };
                foreach (var group in parts.GroupBy(p => p.Name))
                {
                    summed.Add((group.Key, 0, group.Sum(p => p.To - p.From)));
                }
                summed.Add(("bind", digested, bound));
                log.Steps("bind", asking, summed.ToArray());
                // Keep the adoption's QPC. Only the next step can submit this head's bound style.
                _tintAdoptedAt = EventLog.Now();
            }
        }
        Note(Mark.Bind);
        StepPackages();
        NoteUnitReady(library);
        if (_uiFrames)
        {
            _nodesAtBind = Count(Performance.Monitor.ObjectNodeCount);
        }
    }

    private void OnTreeProcess() => Note(Mark.Tree);

    /// <summary>
    /// SF6: one "hole" steps row for a frame whose post-draw came over 25 ms after the last: its parts from the last
    /// post-draw (idle: input, physics, the loop's wait; tree: the tree's first message flush, timers and tweens;
    /// early and late: the nodes that process before and after the shell; the shell's own parts; flush: the deferred
    /// calls, layout and redraw callbacks before the draw; draw), the garbage collector's pause and its collections.
    /// A mark this frame did not note merges into the next part.
    /// </summary>
    private void FrameHole(EventLog log, long drawn)
    {
        var from = _lastDrawn;
        var parts = new List<(string Name, long From, long To)>();
        var previous = from;
        for (var i = 0; i < (int)Mark.Count; i++)
        {
            if (_marks[i] > previous && _marks[i] <= drawn)
            {
                parts.Add((MarkParts[i], previous, _marks[i]));
                previous = _marks[i];
            }
        }
        if (_preDrawQpc > previous)
        {
            parts.Add(("flush", previous, _preDrawQpc));
            previous = _preDrawQpc;
        }
        parts.Add(("draw", previous, drawn));
        // The deferred calls queued while the nodes processed, split at the bind's queued marks: "q.before" (queued
        // before the bind), "q.<part>" (queued by that part of the bind), "q.after" (queued after it).
        var deferred = parts.FindIndex(p => p.Name == "deferred");
        var queued = _queued.Where(q => q.At > from && q.At <= drawn).ToList();
        if (deferred >= 0 && queued.Count > 0)
        {
            var (_, start, end) = parts[deferred];
            var split = new List<(string Name, long From, long To)>();
            var at = start;
            foreach (var (mark, time) in queued)
            {
                split.Add(("q." + mark, at, time));
                at = time;
            }
            split.Add(("q.after", at, end));
            parts.RemoveAt(deferred);
            parts.InsertRange(deferred, split.GroupBy(p => p.Name).Select(g => (g.Key, 0L, g.Sum(p => p.To - p.From))));
        }
        _queued.Clear();
        var pause = GC.GetTotalPauseDuration() - _gcPause;
        var collections = GC.CollectionCount(0) - _gcCount;
        log.Append(json =>
        {
            json.WriteString("t", "steps");
            json.WriteString("what", "hole");
            json.WriteNumber("qpc", from);
            foreach (var (name, a, b) in parts)
            {
                json.WriteNumber(name + "_ms", Math.Round((b - a) * 1000.0 / System.Diagnostics.Stopwatch.Frequency, 3));
            }
            json.WriteNumber("gc_ms", Math.Round(pause.TotalMilliseconds, 3));
            json.WriteNumber("gc_collections", collections);
            // Nodes the shell's step added (a rebuilt row), and the objects the whole frame added.
            json.WriteNumber("nodes_shell", _nodesAtBind - _nodesAtShell);
            json.WriteNumber("nodes_frame", Count(Performance.Monitor.ObjectNodeCount) - _nodesAtShell);
            json.WriteNumber("objects_frame", Count(Performance.Monitor.ObjectCount) - _objectsAtShell);
            json.WriteNumber("total_ms", Math.Round((drawn - from) * 1000.0 / System.Diagnostics.Stopwatch.Frequency, 3));
        });
    }

    /// <summary>Before Godot draws and presents its frame (RenderingServer's frame_pre_draw).</summary>
    private void OnFramePreDraw() => _preDrawQpc = EventLog.Now();

    /// <summary>
    /// After Godot drew its frame (frame_post_draw): one ui_frame row naming the 3D frame submitted in the same process
    /// frame. A Godot frame without one gets no row.
    /// </summary>
    private void OnFramePostDraw()
    {
        var drawn = EventLog.Now();
        if (_submittedThisFrame is { } frameId && _preDrawQpc != 0)
        {
            _log?.UiFrame(_preDrawQpc, frameId, drawn);
        }
        if (_log is { } holes)
        {
            if (_lastDrawn != 0 && drawn - _lastDrawn > System.Diagnostics.Stopwatch.Frequency / 40)
            {
                FrameHole(holes, drawn);
            }
            _lastDrawn = drawn;
            _gcPause = GC.GetTotalPauseDuration();
            _gcCount = GC.CollectionCount(0);
        }
        _submittedThisFrame = null;
        _preDrawQpc = 0;
    }

    /// <summary>SF6: a node whose _Process notes one mark, the first node to run (lowest priority) or the last.</summary>
    private sealed partial class FrameMark : Node
    {
        public Action? At { get; set; }
        public override void _Process(double delta) => At?.Invoke();
    }

    public override void _ExitTree()
    {
        Close();
    }

    private void Close()
    {
        if (!_hadFocus)
        {
            _log?.LostForeground();
            _input?.LostForeground();
        }
        _input?.Dispose();
        _input = null;
        CloseSession();
        CloseCore();
    }

    /// <summary>
    /// Drains posted keys before close. The measurement logs require the session's correctness control; otherwise
    /// CloseCore releases the session with the host. D02-CU-01: a close of the window has run the control on a worker
    /// already (<see cref="BeginClose"/>); a quit the shell itself asks for (a script's end, d02-quit, the first correct
    /// frame of a cold start) still runs it here, on this thread. K2 P2: those are a test's own flags. Every other quit has
    /// asked about unsaved text by now, since nothing here can ask any more.
    /// </summary>
    private void CloseSession()
    {
        if (!_session || _hostLibrary is not { } library)
        {
            return;
        }
        try
        {
            EndKeys(library);
        }
        catch (Exception error)
        {
            // The tree is on its way out: what the window cannot follow any more must not keep the session from its close.
            GD.PushError($"the keys' end was not followed: {error.Message}");
        }
        ShellAdapters.Each(adapter => (adapter as ILifecycleAdapter)?.Closing(library, _host));
        _session = false;
        if (_log is null && _startup is null) return;
        var code = library.CloseSession(_host, _shownRevision, out var pass);
        if (code != HostLibrary.Ok)
        {
            var error = library.LastError(_host);
            GD.PushError($"m6h_close_session: {code}: {error}");
            pass = false;
            if (ShellAdapters.Lifecycle.Abandons(code == HostLibrary.SessionRefused, error))
            {
                GetTree().Quit(ShellAdapters.Lifecycle.ExitCode);
            }
        }
        else
        {
            _log?.Correctness(pass, HostLibrary.CorrectnessControl, library.Check(_host));
        }
        if (_firstShown is { } shown)
        {
            _startup?.FirstCorrectFrame(shown.FrameId, shown.DisplayQpc, pass);
        }
    }

    /// <summary>Brief SF2: every posted key is committed and answered before the session closes. K2 P2: one of them may have opened
    /// another solve, and that one is closed.</summary>
    private void EndKeys(HostLibrary library)
    {
        if (!_session)
        {
            return;
        }
        if (library.KeyDrain(_host) != HostLibrary.Ok) GD.PushWarning($"m6h_key_drain: {library.LastError(_host)}");
        FollowSolve();
        PollKeys(library);
    }

    /// <summary>D02-CU-01: whether a close runs the session's correctness control (the measurement logs ask for it). K2 P2: the
    /// close of a solve in its own folder always does.</summary>
    private bool ControlOnClose => _session && _hostLibrary is not null &&
        (_log is not null || _startup is not null || ShellAdapters.Lifecycle.Durable);

    /// <summary>D02-CU-01: set once the window's close has begun; the main thread then leaves the host alone.</summary>
    private bool _closeBegun;
    /// <summary>D02-CU-01: the correctness control running on a worker thread, from the close until it answers.</summary>
    private System.Threading.Tasks.Task<ClosedSession>? _closing;
    private readonly record struct ClosedSession(int Code, bool Pass, string Error, string Check);

    /// <summary>
    /// D02-CU-01: the longest the close waits for the correctness control. It replays every committed press twice (a
    /// reopen of the journal and an independent replay), so it takes about as long as a deep session's open (deep-2:
    /// 3,321 letters); past this bound the run row records no pass and the process ends without waiting further.
    /// </summary>
    internal static readonly TimeSpan CloseControlLimit = TimeSpan.FromMinutes(30);

    /// <summary>
    /// D02-CU-01: the window's close while the session's correctness control is owed. The window leaves the screen at
    /// once, the posted keys are drained, and this thread stops using the host: the session flag drops (so a deferred
    /// key send returns at once), the shell's subtree stops processing, the window hook goes and the frame rows stop.
    /// The control then runs on a worker thread while Godot's main loop keeps answering the window's messages.
    /// <see cref="CloseWatch"/> finishes the close when it answers: its rows are written and the shell quits, and the
    /// quit stops the host in order (<see cref="CloseCore"/>).
    /// </summary>
    private void BeginClose()
    {
        if (_closeBegun || !IsInsideTree())
        {
            return;
        }
        // K2 P2: the keys on their way end first, since one may open another solve: the question, the texts and the close are
        // about the one that is open then.
        if (ShellAdapters.Lifecycle.Durable)
        {
            if (_hostLibrary is { } durable) EndKeys(durable);
        }
        if (ClosesThen()) return;
        // An open file dialog goes first: the engine does not end well over it.
        if (!FileDialogs.Leaves(BeginClose))
        {
            return;
        }
        // K2 P3: the window stays until the session keeps every text, or the solver decided on what would be lost.
        if (!PrepareUnitClose()) return;
        try
        {
            if (!ShellAdapters.Services.Leaves(BeginClose))
            {
                Rises();
                return;
            }
        }
        finally { UnitEnd.Asks(); }
        _closeBegun = true;
        FileDialogs.Files.Drop();
        // Without a control to run, the quit closes the session (CloseSession).
        if (!ControlOnClose || _hostLibrary is not { } library)
        {
            GetTree().Quit(ShellAdapters.Lifecycle.ExitCode);
            return;
        }
        HideWindow();
        EndKeys(library);
        ShellAdapters.Each(adapter => (adapter as ILifecycleAdapter)?.Closing(library, _host));
        _session = false;
        ProcessMode = ProcessModeEnum.Disabled;
        WindowHook.Remove();
        StopFrameRows();
        var host = _host;
        var shown = _shownRevision;
        _closing = System.Threading.Tasks.Task.Run(() =>
        {
            try
            {
                var code = library.CloseSession(host, shown, out var pass);
                return code == HostLibrary.Ok
                    ? new ClosedSession(code, pass, "", library.Check(host))
                    : new ClosedSession(code, false, library.LastError(host), "");
            }
            catch (Exception error)
            {
                // A failure inside the control is no pass; the close still finishes.
                return new ClosedSession(-1, false, error.Message, "");
            }
        });
        GetTree().Root.AddChild(new CloseWatch { Target = this, Began = System.Diagnostics.Stopwatch.GetTimestamp() });
    }

    /// <summary>D02-CU-01: after the control answered (or its bound passed): its rows, then the quit.</summary>
    private void FinishClose(bool answered)
    {
        if (answered && _closing is { } closing)
        {
            var closed = closing.Result;
            if (closed.Code != HostLibrary.Ok)
            {
                GD.PushError($"m6h_close_session: {closed.Code}: {closed.Error}");
            }
            else
            {
                _log?.Correctness(closed.Pass, HostLibrary.CorrectnessControl, closed.Check);
            }
            if (_firstShown is { } first)
            {
                _startup?.FirstCorrectFrame(first.FrameId, first.DisplayQpc, closed.Code == HostLibrary.Ok && closed.Pass);
            }
            if (TellClose(closed))
            {
                return;
            }
        }
        else
        {
            // The worker may still be inside the host, so nothing on this thread may reach it, the tree's own close
            // included: the logs close with no pass and the process ends here (exit code 3). The language runtime
            // ends when its input closes.
            GD.PushError($"m6h_close_session: the correctness control did not answer within {CloseControlLimit.TotalSeconds:0} s");
            _startup?.Dispose();
            _startup = null;
            _log?.Dispose();
            _log = null;
            System.Environment.Exit(3);
        }
        GetTree().Quit(ShellAdapters.Lifecycle.ExitCode);
    }

    /// <summary>K2 P2: a solve that did not close whole, or whose end is unknown, is told before the window goes, and so is a
    /// session that the host refused to close. The window comes back with the lifecycle's sheet, and the solver's answer
    /// quits. A session that the host kept open runs on behind the sheet. A measured run is not told: it ends.</summary>
    private bool TellClose(ClosedSession closed)
    {
        var stays = closed.Code == HostLibrary.SessionRefused;
        if (_unitClose)
        {
            UnitEnd.Closed(closed.Code == HostLibrary.Ok && closed.Pass, stays && closed.Error.StartsWith(ServiceAnswers.Confirm, StringComparison.Ordinal),
                ShellAdapters.Services.Set.Documents.Where(document => document.Dirty).Select(document => document.Text));
            return false;
        }
        try
        {
            if (!ShellAdapters.Lifecycle.Tells(closed.Code == HostLibrary.Ok, stays, closed.Error, closed.Check, QuitNow))
            {
                return false;
            }
        }
        catch (Exception error)
        {
            // The window is hidden: a sheet that cannot open must not keep the process. A session that the host kept open
            // keeps the window all the same, since its unsaved text would go with the quit.
            GD.PushError($"the close was not told: {error.Message}");
            if (!stays)
            {
                return false;
            }
        }
        _closing = null;
        _closeBegun = false;
        _session = stays;
        ProcessMode = ProcessModeEnum.Inherit;
        var window = (IntPtr)DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle);
        if (window != IntPtr.Zero)
        {
            if (_modules.Count > 0)
            {
                WindowHook.Install(window, _modules);
            }
            ShowWindow(window, 5);
            Rises();
        }
        return true;
    }

    // A question of the close is seen, also in a window that was minimized: a practice copy is asked to close by its solve's window.
    private static void Rises()
    {
        var window = (IntPtr)DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle);
        if (window != IntPtr.Zero && DisplayServer.WindowGetMode() == DisplayServer.WindowMode.Minimized) ShowWindow(window, 9);
    }

    private void QuitNow()
    {
        _session = false;
        GetTree().Quit();
    }

    /// <summary>D02-CU-01: takes the window off the screen without waiting for the close (Win32 SW_HIDE).</summary>
    private static void HideWindow()
    {
        var window = (IntPtr)DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle);
        if (window != IntPtr.Zero)
        {
            ShowWindow(window, 0);
        }
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr window, int command);

    /// <summary>D02-CU-01: polls the close's worker from outside the shell's subtree, which no longer processes.</summary>
    private sealed partial class CloseWatch : Node
    {
        public Shell? Target { get; init; }
        public long Began { get; init; }

        public override void _Ready()
        {
            Name = "CloseWatch";
            ProcessMode = ProcessModeEnum.Always;
        }

        public override void _Process(double delta)
        {
            if (Target is not { } shell || !IsInstanceValid(shell) || shell._closing is not { } closing)
            {
                return;
            }
            // In a unit the practice copy, which was asked to close before, has a little time for it.
            var waited = System.Diagnostics.Stopwatch.GetElapsedTime(Began);
            if (waited < PracticeWindow.CloseLimit && ShellAdapters.Practice.Holds()) return;
            if (closing.IsCompleted || waited > CloseControlLimit)
            {
                SetProcess(false);
                shell.FinishClose(closing.IsCompleted);
            }
        }
    }

    /// <summary>The ui_frame and frame-hole rows stop: the close's frames are no measurement.</summary>
    private void StopFrameRows()
    {
        if (_uiFrames)
        {
            RenderingServer.FramePreDraw -= OnFramePreDraw;
            RenderingServer.FramePostDraw -= OnFramePostDraw;
            _uiFrames = false;
            if (_markedTree is { } tree)
            {
                tree.ProcessFrame -= OnTreeProcess;
                _markedTree = null;
            }
        }
    }

    /// <summary>Closes the event log, the host, the surface and the libraries; the input echo stays.</summary>
    private void CloseCore()
    {
        if (D02.ShellJumble.On) D02.ShellGrip.Disconnect();
        StopFrameRows();
        CloseUnit();
        // The modules go before the log closes, so that their last rows reach it.
        WindowHook.Remove();
        EachModule(module => module.Dispose());
        _modules.Clear();
        _editor = null;
        _startup?.Dispose();
        _startup = null;
        _log?.Dispose();
        _log = null;
        // K2 P2: on every teardown. A start that failed after the lifecycle began has not attached it yet, and the frame that
        // opens next must not find the host it began with.
        _attached = false;
        ShellAdapters.Each(adapter => adapter.Detach());
        if (_host != IntPtr.Zero && _hostLibrary is { } library)
        {
            library.Destroy(_host);
            _host = IntPtr.Zero;
        }
        // A preload that no host took: freeing it waits for its loads, so none runs after the library is freed.
        if (_preload != IntPtr.Zero && _hostLibrary is { } preloads)
        {
            preloads.FreePreload(_preload);
            _preload = IntPtr.Zero;
        }
        _surface?.Dispose();
        _surface = null;
        _hostLibrary?.Dispose();
        _hostLibrary = null;
        _core?.Dispose();
        _core = null;
    }

    internal void FlushMotion(bool reduced = false)
    {
        if (!_session || _hostLibrary is not { } library || (!reduced && D02.ShellMotion.Keys.Count == 0)) return;
        D02.ShellTurn.CutMotion(library, _host, reduced);
        D02.ShellMotion.Flush();
    }

    internal void FollowRawClip()
    {
        if (!_localOpen || _localShape is not { } shape || _hostLibrary is not { } library) return;
        if (D02.ShellMotion.StepRawClip(_localCap, _localRaw) is float h && _localCap is int cell)
        {
            Require(library, "m6h_set_view_focus", library.SetViewFocus(_host, HostLibrary.Local,
                HostLibrary.ProjectionStereographic, (uint)cell, h, shape.Spread));
            D02.ShellPick.ViewMoved();
        }
    }
}
