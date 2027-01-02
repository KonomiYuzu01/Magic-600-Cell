using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static SettingsAdapter Settings { get; } = new();
}

/// <summary>
/// P11.1 to P11.9, P11.49: adapter for the unified Settings page (<see cref="Parts.Settings"/>).
/// Joins <see cref="SettingsPage"/> and <see cref="SettingsPageView"/> to <see cref="AppearancePanel"/>,
/// <see cref="TuningPanel"/>, <see cref="OwnSettings"/>, <see cref="SoundHear"/>, <see cref="PieceAdapter"/>,
/// <see cref="RailAdapter"/>, <see cref="ModulesAdapter"/>, and <see cref="OverlayAdapter"/>.
/// Never polls the host per frame; never writes while "Hold to see the old look" is held.
/// </summary>
internal sealed class SettingsAdapter : IShellAdapter, ISettingsHost
{
    public const string TypeScaleRow = "type.scale.set", MotionPresetRow = "motion.preset.set";

    private sealed class ForwardPreview(SettingsAdapter owner) : ISoundPreview
    {
        public void Hear(SoundPlay play, int level) => owner.SoundPreview.Hear(play, level);
    }

    private AdapterSeat? _seat;
    private ShellChrome? _chrome;
    private AppearancePanel? _appearance;
    private TuningPanel? _tuning;
    private Func<KeySettings?>? _keys;
    private Action<string, string?>? _run;
    private string? _startTheme;
    private SettingsPage? _model;
    private SettingsPageView? _view;
    private LookHold? _hold;
    private SoundHear? _hear;
    private bool _askedModules;
    private readonly Dictionary<string, SoundSetData?> _soundSets = new(StringComparer.Ordinal);

    /// <summary>P11.4: window-level settings persisted in settings.json alongside Appearance.</summary>
    public WindowSettings Window { get; } = new();

    /// <summary>P11.5: small preview sink invoked on "Hear it"; defaults to silent and opens no sound device.</summary>
    public ISoundPreview SoundPreview { get; set; } = new SilentSoundPreview();

    public string? Missing => null;

    /// <summary>Called once by ShellChrome while building the frame so Settings edits the same Appearance and Tuning.</summary>
    internal void Bind(ShellChrome chrome, AppearancePanel appearance, TuningPanel? tuning, Func<KeySettings?> keys, Action<string, string?> run, string startTheme)
    {
        (_chrome, _appearance, _tuning, _keys, _run, _startTheme) = (chrome, appearance, tuning, keys, run, startTheme);
        _hold = new LookHold(appearance.Look, startTheme, () => ActiveStyleId, DrawHoldPreview);
        _hear = new SoundHear(LoadSoundSet, () => Time.GetTicksMsec() / 1000.0, new ForwardPreview(this));
        appearance.Changed += OnAppearanceChanged;
        Window.Changed += OnWindowSettingsChanged;
        RerunSetting.Window.Changed += MarkDirty;
        if ((!PartStyles.Stands || PartStyles.Now.Name == PlainStyle.Id) && !string.IsNullOrEmpty(Window.StyleId) && Window.StyleId != PlainStyle.Id)
            ApplyActiveStyle(Window.StyleId);
    }

    private string ActiveStyleId => PartStyles.Stands && PartStyles.Now.Name != PlainStyle.Id && Window.StyleId == PlainStyle.Id ? PartStyles.Now.Name : Window.StyleId;

    /// <summary>Creates the single Settings page control for <see cref="ShellParts.Brought"/>.</summary>
    internal IPartControl? Part(ShellChrome chrome)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving || _appearance == null) return null;
        _model = new SettingsPage(this);
        _view = new SettingsPageView(_model, BuildActions(), () => chrome.Frame.Tokens)
        {
            Copy = ShellAdapters.Overlay.Copy,
        };
        return _view;
    }

    public bool Handles(string command, string? argument) => command switch
    {
        SettingsList.Row => _view != null && GodotObject.IsInstanceValid(_view),
        TypeScaleRow or MotionPresetRow => _appearance != null && GodotObject.IsInstanceValid(_appearance),
        _ => false,
    };

    public string? Unavailable(string command, string? argument) => command switch
    {
        SettingsList.Row => string.IsNullOrWhiteSpace(argument) ? null : SettingsList.Reason(All(), argument),
        TypeScaleRow => string.IsNullOrWhiteSpace(argument) ? "it needs a size such as 100% or 125%" : WindowSettings.ParseTypeScale(argument) == null ? "size must be between 75% and 200%" : null,
        MotionPresetRow => string.IsNullOrWhiteSpace(argument) ? "it needs quiet, full or none" : WindowSettings.ParseMotionPreset(argument) == null ? "it takes quiet, full or none" : null,
        _ => null,
    };

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == SettingsList.Row)
        {
            if (_seat == null || _view == null || !GodotObject.IsInstanceValid(_view)) return;
            var view = _view;
            ShellAdapters.Reveal(_seat, SettingsList.Row, () => view, frame => frame.ShowPart(Parts.Settings), () => view.Reveal(argument));
            return;
        }
        if (command == TypeScaleRow && WindowSettings.ParseTypeScale(argument) is { } scale && _appearance != null)
        {
            _appearance.Edit(a => a.SetDisplayScale(scale), true, false);
            return;
        }
        if (command == MotionPresetRow && WindowSettings.ParseMotionPreset(argument) is { } move && _appearance != null)
        {
            D03.RowsSettings.Edit("reduced_motion", asked, _appearance, a => a.Movements = move, true, false);
        }
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        ShellAdapters.Piece.SetCap(Window.PinnedCap);
        seat.Feed.Received += OnReceipt;
        seat.Feed.Closed += MarkDirty;
        seat.Frame.Rebuilt += MarkDirty;
        seat.Frame.Recoloured += MarkDirty;
        if (seat.Frame.Needs != null) seat.Frame.Needs.Changed += MarkDirty;
        ShellAdapters.Overlay.Session.Changed += OnOverlayChanged;
        ShellAdapters.Modules.Changed += MarkDirty;
        RefreshCopy(ShellAdapters.Overlay.Copy);
        MarkDirty();
    }

    public void Step(ulong adopted) { }

    public void Detach()
    {
        _hold?.End();
        if (_seat is { } seat)
        {
            seat.Feed.Received -= OnReceipt;
            seat.Feed.Closed -= MarkDirty;
            seat.Frame.Rebuilt -= MarkDirty;
            seat.Frame.Recoloured -= MarkDirty;
            if (seat.Frame.Needs != null) seat.Frame.Needs.Changed -= MarkDirty;
        }
        if (_appearance != null) _appearance.Changed -= OnAppearanceChanged;
        Window.Changed -= OnWindowSettingsChanged;
        RerunSetting.Window.Changed -= MarkDirty;
        ShellAdapters.Overlay.Session.Changed -= OnOverlayChanged;
        ShellAdapters.Modules.Changed -= MarkDirty;
        (_seat, _chrome, _appearance, _tuning, _keys, _run, _model, _view, _hold, _hear, _askedModules) =
            (null, null, null, null, null, null, null, null, null, null, false);
        _soundSets.Clear();
    }

    /// <summary>P11.3: window focus loss immediately releases "Hold to see the old look" without writing.</summary>
    internal void FocusLost() => _hold?.FocusLost();

    /// <summary>P11.49: updates the practice-copy line under Settings' title.</summary>
    internal void RefreshCopy(string? copy)
    {
        if (_view != null && GodotObject.IsInstanceValid(_view)) _view.Copy = copy;
    }

    // ----- ISettingsHost -----

    public IReadOnlyList<Setting> All()
    {
        if (_appearance == null) return Array.Empty<Setting>();
        string styleId = ActiveStyleId;
        IReadOnlyDictionary<string, IReadOnlyList<string>> offered = OfferedSwaps(styleId);
        return SettingsList.OfPage(
                _appearance.Look,
                Window,
                _keys?.Invoke(),
                styleId: styleId,
                offeredSwaps: offered,
                handOver: HandOverNow(),
                showAllParts: _seat?.Frame.Needs?.All == true,
                rerun: RerunSetting.Window.On,
                startTheme: _startTheme,
                thisRun: id => ShellAdapters.Overlay.Session.Settings?.IsRunOnly(id) == true)
            .Concat(SettingsList.OfSounds(_appearance.Look.Sound, _hear?.Cues ?? SoundHear.DefaultCues))
            .ToArray();
    }

    public string? Back(Setting setting, UserEvent asked)
    {
        if (asked is not { Kind: "click", Input: "settings" } && SettingRows.Refused(asked) is { } refused) return refused;
        if (_appearance == null) return RowWords.NotBuilt;
        switch (setting.Id)
        {
            case SettingsList.StyleSettingId:
                SetStyle(PlainStyle.Id);
                return null;
            case SettingsList.SummarySetting:
                Window.ReviewSummary = true;
                return null;
            case SettingsList.RerunSettingId:
                RerunSetting.Window.On = true;
                Window.RerunPaused = false;
                return null;
            case SettingsList.HandOverSettingId:
                return SetHandOver(true);
            case SettingsList.PinnedCapSettingId:
                SetPinnedCap(PiecePages.DefaultCap);
                return null;
            case SettingsList.ShowAllPartsSettingId:
                SetShowAllParts(false);
                return null;
            case SettingsList.SecondPlaceSettingId:
                Window.ForgetSecondWindowPlace();
                return null;
            case "keys.set":
                _run?.Invoke("keymap.preset.set", KeySets.Default);
                return null;
            case "keys.disclosure":
                _run?.Invoke(KeyDisclosure.Row, _keys?.Invoke()?.DisclosureDefault == true ? "on" : "off");
                return null;
            case "keys.own":
                _run?.Invoke("keymap.defaults", null);
                return null;
        }
        bool rebuild = setting.Id is "appearance.theme" or "appearance.density" or "appearance.scale" or "appearance.character"
            or "appearance.rewards" or "appearance.buttons" or "appearance.signs" or "appearance.checklist" or SettingsList.NamesSettingId
            or "motion.movements" || setting.Id.StartsWith("appearance.rewards.", StringComparison.Ordinal) || setting.Id.StartsWith(SettingsList.SwapPrefix, StringComparison.Ordinal);
        bool scene = setting.Id is "appearance.theme" or "appearance.scene" || setting.Id.StartsWith(SettingsList.EffectPrefix, StringComparison.Ordinal);
        if (OwnSettings.RunOnlyPath(setting.Id) is { } runPath)
            ShellAdapters.Overlay.Session.Settings?.ByHand(runPath);
        bool changed = false;
        string styleId = ActiveStyleId;
        _appearance.Edit(a => changed = SettingsList.SetBack(a, setting.Id, _startTheme, styleId), rebuild, scene);
        if (changed && setting.Id.StartsWith(SettingsList.SwapPrefix, StringComparison.Ordinal))
            ApplyActiveStyle(styleId);
        return changed ? null : "this setting has no reset here";
    }

    public (IReadOnlyList<Consent>? All, string? Why) Consents()
    {
        if (!_askedModules && ShellAdapters.Modules.List == null && ShellAdapters.Overlay.Session.Off == null)
        {
            _askedModules = true;
            ShellAdapters.Modules.Look();
        }
        return ShellAdapters.Modules.Consents();
    }

    public string? Withdraw(Consent consent, UserEvent asked)
    {
        if (asked is not { Kind: "click", Input: "settings" } && SettingRows.Refused(asked) is { } refused) return refused;
        return ShellAdapters.Modules.Withdraw(consent, asked);
    }

    // ----- actions for SettingsPageView -----

    private SettingsActions BuildActions() => new(
        Look: () => _appearance!.Look,
        Window: Window,
        Hold: _hold!,
        EditLook: EditLook,
        ActiveStyle: () => ActiveStyleId,
        StyleIds: () => _chrome?.Styles.Ids ?? new[] { PlainStyle.Id },
        SetStyle: SetStyle,
        OfferedSwaps: OfferedSwaps,
        SetRerun: on => { RerunSetting.Window.On = on; if (on) Window.RerunPaused = false; },
        SetRerunPaused: paused => { Window.RerunPaused = paused; RerunSetting.Window.On = !paused; },
        Rerun: () => RerunSetting.Window.On,
        HandOver: HandOverNow,
        SetHandOver: on => { if (SetHandOver(on) is { } why) _seat?.Frame.Say(why, true); },
        SetPinnedCap: SetPinnedCap,
        ShowAllParts: () => _seat?.Frame.Needs?.All == true,
        SetShowAllParts: SetShowAllParts,
        ForgetSecondWindow: () => Window.ForgetSecondWindowPlace(),
        HearSound: HearCue,
        Layouts: BuildLayouts,
        CurrentLayout: () => _seat?.Frame.Workspace ?? Rooms.Id(Room.Solve),
        PaneTitle: id => _seat?.Frame.PaneName(id) ?? Parts.NameOf(id),
        SelectLayout: id => _run?.Invoke(Rooms.Row, Rooms.Argument + id),
        OwnChangesList: () => ShellAdapters.Overlay.Session.Own(),
        AskOwnChange: (row, place) => _seat?.Run(row, place, UserEvent.Click(row)),
        CopySixCs: sixCs => { DisplayServer.ClipboardSet(sixCs); _seat?.Frame.Say(OwnChanges.CopiedSixCs); },
        AskKeys: (row, arg) => _run?.Invoke(row, arg),
        TuningModel: () => _tuning?.Model,
        RunTuning: (row, arg) => _tuning?.Execute(row, arg),
        OpenOwnChanges: () => _seat?.Run(OwnChanges.OpenRow, null, UserEvent.Click(OwnChanges.OpenRow)));

    private void EditLook(string id, Action<Appearance> change, bool rebuild, bool scene)
    {
        if (_appearance == null) return;
        if (OwnSettings.RunOnlyPath(id) is { } runPath)
            ShellAdapters.Overlay.Session.Settings?.ByHand(runPath);
        _appearance.Edit(change, rebuild, scene);
        if (id.StartsWith(SettingsList.SwapPrefix, StringComparison.Ordinal))
            ApplyActiveStyle(ActiveStyleId);
    }

    private void SetStyle(string id)
    {
        Window.StyleId = id;
        ApplyActiveStyle(id);
    }

    private void ApplyActiveStyle(string id)
    {
        if (_chrome == null || _appearance == null) return;
        if (!_chrome.PutStyle(id)) return;
        IReadOnlyDictionary<string, string> swaps = _appearance.Look.Swaps(id);
        if (id != PlainStyle.Id && swaps.Count > 0)
            PartStyles.Put(_chrome.Styles.Look(id, _chrome.Frame.Tokens, swaps: swaps));
    }

    // P11.3: redraws preview tokens/style on hold and restores live tokens/style on release WITHOUT touching OwnSettings or Overlay.
    private void DrawHoldPreview(Appearance preview)
    {
        if (_chrome == null) return;
        TokenSet next = preview.Resolve();
        TokenSet current = _chrome.Frame.Tokens;
        bool rebuild = next.Theme.Id != current.Theme.Id || next.Density != current.Density || Math.Abs(next.DisplayScale - current.DisplayScale) > 0.001;
        _chrome.Frame.ApplyTokens(next, rebuild);
        string drawnStyle = _hold?.Active == true && _hold.HeldId == SettingsList.StyleSettingId ? PlainStyle.Id : ActiveStyleId;
        if (drawnStyle == PlainStyle.Id)
            PartStyles.Put(_chrome.Styles.Look(PlainStyle.Id, next));
        else if (_chrome.Styles.Why(drawnStyle) == null)
            PartStyles.Put(_chrome.Styles.Look(drawnStyle, next, swaps: preview.Swaps(drawnStyle)));
    }

    private IReadOnlyDictionary<string, IReadOnlyList<string>> OfferedSwaps(string styleId)
    {
        if (_chrome == null || _appearance == null || string.IsNullOrEmpty(styleId) || styleId == PlainStyle.Id)
            return new Dictionary<string, IReadOnlyList<string>>();
        if (_chrome.Styles.Why(styleId) != null)
            return new Dictionary<string, IReadOnlyList<string>>();
        return _chrome.Styles.Look(styleId, _chrome.Frame.Tokens).Swaps;
    }

    private bool? HandOverNow()
    {
        OrbitPlan? plan = ShellAdapters.Rail.Plan;
        if (plan == null || _seat?.Feed.Last == null) return null;
        return plan.Told ?? true;
    }

    private string? SetHandOver(bool on)
    {
        if (ShellAdapters.Rail.Plan is not { } plan || _seat?.Feed.Last == null)
            return "open a solve to change the hand-over sheet";
        plan.Set(PlanEdit.Told(on));
        return null;
    }

    private void SetPinnedCap(int cap)
    {
        Window.SetPinnedCap(cap);
        ShellAdapters.Piece.SetCap(cap);
    }

    private void SetShowAllParts(bool on)
    {
        if (_seat?.Frame.Needs is { } needs) needs.ShowAll(on);
    }

    private void HearCue(string cue)
    {
        if (_appearance == null || _hear == null) return;
        string styleId = ActiveStyleId;
        string? soundsSwap = _appearance.Look.Swap(styleId, "sounds");
        _hear.Hear(cue, _appearance.Look.Sound, styleId, _appearance.Look.Family.Scheme, soundsSwap);
    }

    private SoundSetData? LoadSoundSet(string styleId)
    {
        if (_soundSets.TryGetValue(styleId, out SoundSetData? cached)) return cached;
        try
        {
            if (ShellChrome.DesignFolder() is not { } folder) return _soundSets[styleId] = null;
            string path = Path.Combine(folder, "styles", styleId, "sounds.json");
            return _soundSets[styleId] = File.Exists(path) ? SoundSetData.Read(File.ReadAllText(path)) : null;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or FormatException)
        {
            return _soundSets[styleId] = null;
        }
    }

    private IReadOnlyList<SettingsLayoutItem> BuildLayouts() =>
        _seat == null ? Array.Empty<SettingsLayoutItem>() : SettingsLayouts.All(_seat.Frame.Workspaces, _seat.Frame.Keeps, _seat.Frame.Model);

    private void OnAppearanceChanged(bool rebuild, bool scene)
    {
        string styleId = ActiveStyleId;
        if (_appearance != null && styleId != PlainStyle.Id && _appearance.Look.Swaps(styleId).Count > 0)
            ApplyActiveStyle(styleId);
        MarkDirty();
    }

    private void OnWindowSettingsChanged()
    {
        ShellAdapters.Piece.SetCap(Window.PinnedCap);
        MarkDirty();
    }

    private void OnOverlayChanged()
    {
        RefreshCopy(ShellAdapters.Overlay.Copy);
        MarkDirty();
    }

    private void OnReceipt(CommandReceipt receipt) => MarkDirty();

    private void MarkDirty() => _view?.MarkDirty();
}
