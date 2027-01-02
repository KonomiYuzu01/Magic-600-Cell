#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The window's sound adapter (SOUND.6 to SOUND.13): owns <see cref="SoundPlayer"/>, connects <see cref="ReceiptSounds"/>
/// and the window's own events to <see cref="Sounds"/>, and puts the sound sign and mute toggle on the top bar.</summary>
internal interface ISoundAdapter : IShellAdapter
{
    void WindowEvent(string eventId, double place = 0);
    void ReplayTurn(double place = 0);
}

internal static partial class ShellAdapters
{
    public static ISoundAdapter Sound { get; } = new SoundAdapter();
}

internal sealed class SoundAdapter : ISoundAdapter
{
    private readonly HashSet<string> _openParts = new(StringComparer.Ordinal);
    private AdapterSeat? _seat;
    private SoundTable? _table;
    private SoundPlayer? _player;
    private Sounds? _sounds;
    private ReceiptSounds? _heard;
    private JobRunSounds? _jobRuns;
    private Button? _button;
    private CapGrips? _grips;
    private string? _designFolder;
    private string? _lastFilter;
    private string? _lastLesson;
    private bool _filterPrimed;
    private bool _paletteWasOpen;
    private bool _findWasSeeking;
    private (int? Cell, int Slots) _lastFound = (null, 0);
    private (ulong Revision, ulong Edition)? _readyRow;
    private bool _gripWasHeld;
    private int? _lastGripStop;
    private bool _sliderWasHeld;
    private int? _lastSliderStop;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn) return;
        _seat = seat;
        try
        {
            string folder = _designFolder = ShellChrome.DesignFolder() ?? throw new IOException("no design folder");
            var motions = MotionTable.Parse(File.ReadAllText(Path.Combine(folder, "motion.json")), seat.Frame.Tokens.System);
            var table = _table = SoundTable.Parse(File.ReadAllText(Path.Combine(folder, "sound-events.json")), motions);
            var player = _player = new SoundPlayer();
            seat.Frame.AddChild(player);

            var sounds = _sounds = new Sounds(table, player, () => Time.GetTicksMsec() / 1000.0)
            {
                Open = CurrentOpening,
                Window = player.CurrentWindowMode,
                SolveStillSeconds = motions.Seconds(RecordWindow.StillMotion, seat.Frame.Tokens.System, false),
            };
            _jobRuns = new JobRunSounds(table);
            SyncStyle();

            ShellAdapters.Lifecycle.Events.Begins(events =>
            {
                _heard?.Dispose();
                _heard = new ReceiptSounds(events, table, IsJumbling, () => ActiveViewPlace(seat));
                _heard.Happened += sounds.Take;
            });

            PlaceButton(seat, player);
            PrimeWindowState(seat);

            PartStyles.Changed += SyncStyle;
            seat.Frame.OnLook(OnLookChanged);
            seat.Frame.WorkspaceSelected += OnWorkspaceSelected;
            seat.Frame.States.Changed += OnStatesChanged;
            seat.Feed.Closed += OnSolveClosed;
            player.DeviceChanged += DressButton;
        }
        catch (Exception ex)
        {
            GD.PushWarning($"the window has no sounds: {ex.Message}");
        }
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _sounds is not { } sounds) return;
        sounds.Sync();

        if (_jobRuns is { } jobs)
        {
            double now = Time.GetTicksMsec() / 1000.0;
            IReadOnlyList<string> fired = jobs.Step(seat.Feed.Jobs.Live, now);
            for (int i = 0; i < fired.Count; i++)
                WindowEvent(fired[i], DockPlace(seat, DockSide.Bottom));
        }

        StepFinder(seat);
        StepReady(seat);
        StepHand(seat);
        StepUnfolded(seat);
    }

    public void Detach()
    {
        PartStyles.Changed -= SyncStyle;
        if (_grips is { } grips && GodotObject.IsInstanceValid(grips))
            grips.Led -= OnGripSettled;
        _grips = null;

        if (_seat is { } seat)
        {
            seat.Frame.OffLook(OnLookChanged);
            seat.Frame.WorkspaceSelected -= OnWorkspaceSelected;
            seat.Frame.States.Changed -= OnStatesChanged;
            seat.Feed.Closed -= OnSolveClosed;
        }

        _heard?.Dispose();
        _heard = null;
        _jobRuns?.Clear();
        _openParts.Clear();

        if (_player is { } player)
        {
            player.DeviceChanged -= DressButton;
            player.StopAll();
            if (GodotObject.IsInstanceValid(player)) player.QueueFree();
        }
        if (_button is { } button && GodotObject.IsInstanceValid(button))
            button.QueueFree();

        (_seat, _table, _player, _sounds, _jobRuns, _button, _designFolder, _lastFilter, _lastLesson) =
            (null, null, null, null, null, null, null, null, null);
        (_filterPrimed, _paletteWasOpen, _findWasSeeking, _gripWasHeld, _sliderWasHeld) =
            (false, false, false, false, false);
        (_lastFound, _readyRow, _lastGripStop, _lastSliderStop) = ((null, 0), null, null, null);
    }

    public void WindowEvent(string eventId, double place = 0)
    {
        if (_sounds is not { } sounds) return;
        SolveOpening of = CurrentOpening() ?? new SolveOpening("", "", null);
        sounds.Take(new SoundStep(of, null, IsJumbling(), new[] { eventId }, Place: place));
    }

    public void ReplayTurn(double place = 0)
    {
        if (_sounds is not { } sounds) return;
        SolveOpening of = CurrentOpening() ?? new SolveOpening("", "", null);
        sounds.ReplayTurn(of, IsJumbling(), place);
    }

    private SolveOpening? CurrentOpening()
    {
        if (ShellAdapters.Lifecycle.Open is { IsOpen: true } open)
            return open.Opening;
        if (_seat?.Feed.Last is { } last)
            return new SolveOpening(last.Session, last.Epoch, last.Opening);
        return null;
    }

    private static bool IsJumbling() => D02.ShellJumble.Feed.State.Mode;

    private void SyncStyle()
    {
        if (_seat is not { } seat || _player is not { } player || _designFolder is not { } folder) return;
        string styleId = PlainStyle.Id;
        string? explicitSounds = null;
        if (PartStyles.Stands)
        {
            styleId = PartStyles.Now.Name;
            if (PartStyles.Now is StyleLook look) explicitSounds = look.Sounds;
        }
        player.SetStyle(folder, styleId, seat.Frame.Tokens.Theme.Id, explicitSounds);
        _sounds?.Sync();
        DressButton();
    }

    private void OnLookChanged()
    {
        SyncStyle();
        _sounds?.Sync();
        DressButton();
    }

    private void OnSolveClosed()
    {
        _jobRuns?.Clear();
        _readyRow = null;
        _lastFilter = null;
        _sounds?.Sync();
        _player?.Hush();
    }

    private void PlaceButton(AdapterSeat seat, SoundPlayer player)
    {
        var button = _button = ChromeWidgets.Tool("", "", toggle: true);
        button.Name = "SoundButton";
        button.FocusMode = Control.FocusModeEnum.All;
        button.Pressed += ToggleSound;
        seat.Frame.BarTools.AddChild(button);
        DressButton();
    }

    private void ToggleSound()
    {
        if (_seat is not { } seat || _sounds is not { } sounds) return;
        seat.Frame.Tokens.ButtonNames.Use("sound");
        if (GodotObject.IsInstanceValid(D03.RowsA.Look))
        {
            D03.RowsSettings.Edit(
                "sound/on",
                UserEvent.Click("sound"),
                D03.RowsA.Look!,
                a =>
                {
                    a.Sound.Muted = !a.Sound.Muted;
                    if (!a.Sound.Muted && a.Sound.Level == 0) a.Sound.Level = null;
                },
                rebuild: false,
                scene: false);
        }
        else
        {
            sounds.Settings.Muted = !sounds.Settings.Muted;
        }
        sounds.Sync();
        DressButton();
    }

    private void DressButton()
    {
        if (_seat is not { } seat || _player is not { } player || _sounds is not { } sounds) return;
        if (_button is not { } button || !GodotObject.IsInstanceValid(button)) return;

        bool muted = sounds.Settings.Muted;
        int? level = sounds.Settings.Level;
        SoundSignState state = player.Tracker.SignState(muted, level);
        string icon = player.Tracker.SignIcon(muted, level);
        int size = seat.Frame.Tokens.Px("icon.small");

        if (state == SoundSignState.NoDevice)
        {
            ChromeIcons.Apply(button, icon, size);
            ChromeIcons.Beside(button, player.Tracker.SignWords(muted, level));
            button.TooltipText = muted ? "Sound: off (no device)" : "Sound: no device";
        }
        else
        {
            ChromeIcons.Named(button, icon, seat.Frame.Tokens, size, "sound", "Sound");
            button.AccessibilityName = state == SoundSignState.Off ? "Sound off" : "Sound";
            button.TooltipText = state == SoundSignState.Off
                ? "Sound: off"
                : level is int lv ? $"Sound: on ({lv}/10)" : "Sound: on";
        }
        button.SetPressedNoSignal(!muted && level != 0);
    }

    private void PrimeWindowState(AdapterSeat seat)
    {
        _lastFilter = seat.Frame.States.Shown.FirstOrDefault(s => s.Id == Special.Filter)?.Words;
        _filterPrimed = true;
        _openParts.Clear();
        foreach (string key in CurrentOpenParts(seat)) _openParts.Add(key);
        _lastLesson = CurrentLesson(seat);
    }

    private void OnWorkspaceSelected(string id)
    {
        if (_seat is not { } seat) return;
        double place = 0.0;
        if (seat.Frame.FindChildren("*", nameof(Button), true, false).OfType<Button>()
            .FirstOrDefault(b => b.HasMeta("workspace") && b.GetMeta("workspace").AsString() == id && b.IsVisibleInTree()) is { } tab)
        {
            place = ControlPlace(seat, tab);
        }
        PrimeOpenParts(seat);
        WindowEvent(SoundTable.RoomChanged, place);
    }

    private void OnStatesChanged()
    {
        if (_seat is not { } seat || !_filterPrimed) return;
        string? now = seat.Frame.States.Shown.FirstOrDefault(s => s.Id == Special.Filter)?.Words;
        if (now == _lastFilter) return;
        _lastFilter = now;
        if (CurrentOpening() == null && now == null) return;
        WindowEvent(SoundTable.Filtered, DockPlace(seat, DockSide.Right));
    }

    private void StepFinder(AdapterSeat seat)
    {
        CommandPalette? palette = seat.Frame.Overlays.GetChildren().OfType<CommandPalette>().FirstOrDefault();
        bool isOpen = palette?.IsOpen == true;
        if (isOpen && !_paletteWasOpen)
            WindowEvent(SoundTable.Found, palette != null ? ControlPlace(seat, palette) : 0.0);
        _paletteWasOpen = isOpen;

        bool seeks = ShellAdapters.Find.Seeks;
        (int? Cell, int Slots) found = (ShellAdapters.Find.Cell, ShellAdapters.Find.Slots?.Count ?? 0);
        if ((_findWasSeeking && !seeks && (found.Cell != null || found.Slots > 0))
            || (found != _lastFound && (found.Cell != null || found.Slots > 0)))
        {
            WindowEvent(SoundTable.Found, ActiveViewPlace(seat));
        }
        _findWasSeeking = seeks;
        _lastFound = found;
    }

    private void StepReady(AdapterSeat seat)
    {
        StepsModel? model = ShellAdapters.Steps.Model;
        bool ready = model is { Row.Steps.Count: > 0, Preview: not null, Busy: false, Refusal: null }
            && D02.ShellPreview.Pair is { Waits: false, Refusal: null };
        if (!ready || model == null)
        {
            if (model == null || model.Row.Steps.Count == 0) _readyRow = null;
            return;
        }
        var key = (model.Row.Revision, model.Row.Edition);
        if (_readyRow == key) return;
        _readyRow = key;
        WindowEvent(SoundTable.Ready, DockPlace(seat, DockSide.Right));
    }

    private void StepHand(AdapterSeat seat)
    {
        if (_grips == null || !GodotObject.IsInstanceValid(_grips))
        {
            _grips = seat.Frame.OnViews.GetNodeOrNull<CapGrips>("CapGrips");
            if (_grips != null) _grips.Led += OnGripSettled;
        }
        if (_grips is { } grips && GodotObject.IsInstanceValid(grips))
        {
            bool held = grips.Holds;
            int? stop = grips.Hand?.Item;
            double place = ActiveViewPlace(seat);
            if (held && !_gripWasHeld)
            {
                _lastGripStop = stop;
                WindowEvent(SoundTable.Taken, place);
            }
            else if (held && stop != null && stop != _lastGripStop)
            {
                _lastGripStop = stop;
                WindowEvent(SoundTable.DialStop, place);
            }
            if (!held) _lastGripStop = null;
            _gripWasHeld = held;
        }

        if (D02.ShellPreview.Here?.Slider is { } slider)
        {
            bool drags = slider.Drags;
            int? at = slider.Pair.Slider?.At;
            if (drags && !_sliderWasHeld)
            {
                _lastSliderStop = at;
                WindowEvent(SoundTable.Taken, 0.0);
            }
            else if (drags && at != null && at != _lastSliderStop)
            {
                _lastSliderStop = at;
                WindowEvent(SoundTable.DialStop, 0.0);
            }
            else if (!drags && _sliderWasHeld && slider.Pair.Slider != null)
            {
                WindowEvent(SoundTable.Settled, 0.0);
            }
            if (!drags) _lastSliderStop = null;
            _sliderWasHeld = drags;
        }
    }

    private void OnGripSettled(int cap, int item, double degrees)
    {
        if (_seat is { } seat)
            WindowEvent(SoundTable.Settled, ActiveViewPlace(seat));
    }

    private void StepUnfolded(AdapterSeat seat)
    {
        bool grew = false;
        double place = 0.0;
        var current = CurrentOpenParts(seat);
        foreach (string key in current)
        {
            if (_openParts.Add(key) && !grew)
            {
                grew = true;
                place = key.StartsWith("dock:Left:", StringComparison.Ordinal) ? -1.0
                    : key.StartsWith("dock:Right:", StringComparison.Ordinal) ? 1.0
                    : ActiveViewPlace(seat);
            }
        }
        _openParts.IntersectWith(current);

        string? lesson = CurrentLesson(seat);
        if (lesson != _lastLesson)
        {
            bool openedNew = lesson != null && _lastLesson != null;
            _lastLesson = lesson;
            if (openedNew && !grew)
            {
                grew = true;
                place = seat.Frame.PaneContent("reference") is { } pane && pane.IsVisibleInTree() ? ControlPlace(seat, pane) : 0.0;
            }
        }

        if (grew) WindowEvent(SoundTable.Grown, place);
    }

    private void PrimeOpenParts(AdapterSeat seat)
    {
        _openParts.Clear();
        foreach (string key in CurrentOpenParts(seat)) _openParts.Add(key);
    }

    private static HashSet<string> CurrentOpenParts(AdapterSeat seat)
    {
        var set = new HashSet<string>(StringComparer.Ordinal);
        foreach (DockSide side in new[] { DockSide.Left, DockSide.Right, DockSide.Bottom })
        {
            DockState dock = seat.Frame.Model.Docks[side];
            if (!string.IsNullOrEmpty(dock.Open)) set.Add($"dock:{side}:{dock.Open}");
            if (!string.IsNullOrEmpty(dock.Revealed)) set.Add($"drawer:{side}:{dock.Revealed}");
        }
        if (seat.Frame.Global is { } g && GodotObject.IsInstanceValid(g))
            foreach (string u in g.Unfolded) set.Add("view:Global:" + u);
        if (seat.Frame.Local is { } l && GodotObject.IsInstanceValid(l))
            foreach (string u in l.Unfolded) set.Add("view:Local:" + u);
        return set;
    }

    private static string? CurrentLesson(AdapterSeat seat) =>
        (seat.Frame.PaneContent("reference") as LearnPane)?.Ladder?.Selected?.Id;

    private static double ActiveViewPlace(AdapterSeat seat) =>
        seat.Frame.RoutedView is { } view && GodotObject.IsInstanceValid(view) && view.IsVisibleInTree()
            ? ControlPlace(seat, view)
            : 0.0;

    private static double DockPlace(AdapterSeat seat, DockSide side) => side switch
    {
        DockSide.Left => -1.0,
        DockSide.Right => 1.0,
        _ => 0.0,
    };

    private static double ControlPlace(AdapterSeat seat, Control control)
    {
        if (!GodotObject.IsInstanceValid(control) || !control.IsVisibleInTree()) return 0.0;
        Rect2 rect = control.GetGlobalRect();
        Rect2 win = seat.Frame.GetGlobalRect();
        return SoundPlace.FromWindowX(rect.Position.X + rect.Size.X * 0.5 - win.Position.X, win.Size.X);
    }
}
