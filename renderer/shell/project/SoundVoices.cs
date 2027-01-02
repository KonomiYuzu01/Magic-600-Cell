#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>Where the program's window stands for SOUND.13: in front, behind another program's window, minimized, or writing a picture or film.</summary>
internal enum SoundWindowMode { Front, Background, Minimized, WritingMedia }

/// <summary>The three states of the sound tool's sign (SOUND.7, SOUND.15).</summary>
internal enum SoundSignState { On, Off, NoDevice }

/// <summary>Maps a horizontal coordinate in the window to [-1, 1] for five-bus panning (SOUND.5, SOUND.6).</summary>
internal static class SoundPlace
{
    public static double FromWindowX(double x, double windowWidth) =>
        windowWidth > 0 && double.IsFinite(x) && double.IsFinite(windowWidth)
            ? Math.Clamp(2.0 * (x / windowWidth) - 1.0, -1.0, 1.0)
            : 0.0;
}

/// <summary>
/// Watches the audio driver and output device list without the engine (SOUND.7). A missing or failing device never stops the program;
/// the sign shows "no device", and when the device list changes to include an output device the player tries again.
/// </summary>
internal sealed class SoundDeviceTracker
{
    private readonly Func<string, bool>? _selectDevice;
    private string? _lastDriver;
    private string[] _lastDevices = Array.Empty<string>();
    private bool _everPolled;

    public SoundDeviceTracker(Func<string, bool>? selectDevice = null) => _selectDevice = selectDevice;

    public bool HasDevice { get; private set; } = true;
    public int Retries { get; private set; }

    /// <summary>The engine's Dummy driver has no device, and WASAPI/PulseAudio list "Default" even when all endpoints are unplugged.</summary>
    public static bool HasOutput(string? driver, IReadOnlyList<string>? devices)
    {
        if (string.IsNullOrWhiteSpace(driver) || string.Equals(driver.Trim(), "Dummy", StringComparison.OrdinalIgnoreCase))
            return false;
        if (devices == null || devices.Count == 0)
            return false;
        for (int i = 0; i < devices.Count; i++)
        {
            string d = devices[i];
            if (!string.IsNullOrWhiteSpace(d) && !string.Equals(d.Trim(), "Default", StringComparison.OrdinalIgnoreCase))
                return true;
        }
        return false;
    }

    public SoundSignState SignState(bool muted, int? level) =>
        !HasDevice ? SoundSignState.NoDevice : muted || level == 0 ? SoundSignState.Off : SoundSignState.On;

    public string SignWords(bool muted, int? level) =>
        SignState(muted, level) == SoundSignState.NoDevice ? "no device" : "";

    public string SignIcon(bool muted, int? level) => SignState(muted, level) switch
    {
        SoundSignState.NoDevice => "sound.low",
        SoundSignState.Off => "cue.mute",
        _ => level is >= 1 and <= 4 ? "sound.low" : "sound",
    };

    public bool Poll(string? driver, IReadOnlyList<string>? devices)
    {
        string[] list = devices?.ToArray() ?? Array.Empty<string>();
        bool listChanged = !_everPolled || _lastDriver != driver || !_lastDevices.SequenceEqual(list, StringComparer.Ordinal);
        if (!listChanged) return false;

        bool wasOk = HasDevice;
        bool shouldRetry = _everPolled || !wasOk;
        _everPolled = true;
        _lastDriver = driver;
        _lastDevices = list;

        if (!HasOutput(driver, list))
        {
            HasDevice = false;
            return wasOk != HasDevice || listChanged;
        }

        bool selected = true;
        if (_selectDevice != null && shouldRetry)
        {
            Retries++;
            try { selected = _selectDevice("Default"); }
            catch { selected = false; }
        }
        HasDevice = selected;
        return wasOk != HasDevice || listChanged;
    }
}

/// <summary>One of the 24 voice slots (SOUND.6).</summary>
internal sealed class VoiceState
{
    public VoiceState(int slot) => Slot = slot;
    public int Slot { get; }
    public bool Active { get; internal set; }
    public long Order { get; internal set; }
    public string Name { get; internal set; } = "";
    public string File { get; internal set; } = "";
    public int Variant { get; internal set; }
    public int Bus { get; internal set; }
    public double Pitch { get; internal set; } = 1.0;
    public double BaseLevel { get; internal set; }
    public double CurrentGain { get; internal set; }
    public double StartedAt { get; internal set; }
    public double EndsAt { get; internal set; }
    public double? TailCutAt { get; internal set; }
    public double? HushedAt { get; internal set; }
    public long? StepTag { get; internal set; }

    public bool IsFrequent => SoundSet.Frequent.Contains(Name);
    public bool IsReward => Name is "reward" or "small-reward";
}

/// <summary>
/// Engine-free voice pool, five-bus routing, turn tail fade, hush envelope, delayed step queue and window-state gate
/// (SOUND.5 to SOUND.7, SOUND.10, SOUND.13). Tested directly on a synthetic clock; <c>SoundPlayer</c> drives 24
/// stream players from its callbacks.
/// </summary>
internal sealed class SoundVoices : ISoundSink
{
    public const int MaxVoices = 24;
    public const double LimiterCeilingDb = -1.0;
    public const double HushTauSeconds = 0.008;
    public const double HushStopSeconds = 0.050;
    public static readonly IReadOnlyList<double> BusPans = Array.AsReadOnly(new[] { -0.7, -0.35, 0.0, 0.35, 0.7 });

    private readonly record struct PendingPlay(double DueAt, SoundPlay Play, long? StepTag);

    private readonly Func<double> _seconds;
    private readonly VoiceState[] _voices = new VoiceState[MaxVoices];
    private readonly List<PendingPlay> _pending = new(8);
    private long _nextOrder;

    public SoundVoices(Func<double> seconds)
    {
        ArgumentNullException.ThrowIfNull(seconds);
        _seconds = seconds;
        for (int i = 0; i < MaxVoices; i++) _voices[i] = new VoiceState(i);
    }

    public SoundSetData? Set { get; set; }
    public double MasterGain { get; set; } = 1.0;
    public SoundWindowMode WindowMode { get; private set; } = SoundWindowMode.Front;
    public IReadOnlyList<VoiceState> Voices => _voices;

    public int ActiveCount
    {
        get
        {
            int count = 0;
            for (int i = 0; i < MaxVoices; i++) if (_voices[i].Active) count++;
            return count;
        }
    }

    public int PendingCount => _pending.Count;
    public bool IsBusy => ActiveCount > 0 || _pending.Count > 0;

    public Action<VoiceState>? OnStart { get; set; }
    public Action<VoiceState>? OnGain { get; set; }
    public Action<VoiceState>? OnStop { get; set; }

    public static int BusOf(double pan)
    {
        if (!double.IsFinite(pan)) return 2;
        double clamped = Math.Clamp(pan, BusPans[0], BusPans[^1]);
        int index = (int)Math.Round((clamped - BusPans[0]) / 0.35, MidpointRounding.AwayFromZero);
        return Math.Clamp(index, 0, BusPans.Count - 1);
    }

    public static int BusForPlace(double place) =>
        BusOf(Math.Clamp(double.IsFinite(place) ? place : 0.0, -1.0, 1.0) * SoundSet.PanScale);

    public static double HushGain(double elapsedSeconds) =>
        elapsedSeconds <= 0.0 ? 1.0 : elapsedSeconds >= HushStopSeconds ? 0.0 : Math.Exp(-elapsedSeconds / HushTauSeconds);

    public static double LinearToDb(double gain) =>
        !double.IsFinite(gain) || gain <= 1e-4 ? -80.0 : 20.0 * Math.Log10(Math.Min(gain, 1.0));

    public static bool AllowsInWindow(string soundName, SoundWindowMode mode) => mode switch
    {
        SoundWindowMode.Front => true,
        SoundWindowMode.Background => soundName is "done" or "small-reward" or "reward",
        SoundWindowMode.Minimized => soundName == "done",
        _ => false,
    };

    public void SetWindowMode(SoundWindowMode mode)
    {
        if (mode == WindowMode) return;
        WindowMode = mode;
        if (mode == SoundWindowMode.Minimized)
        {
            Hush();
            return;
        }
        if (mode == SoundWindowMode.WritingMedia)
        {
            StopAll();
            return;
        }
        if (mode == SoundWindowMode.Background)
        {
            _pending.RemoveAll(p => !AllowsInWindow(p.Play.Name, SoundWindowMode.Background));
            double now = _seconds();
            for (int i = 0; i < MaxVoices; i++)
            {
                VoiceState v = _voices[i];
                if (v.Active && !AllowsInWindow(v.Name, SoundWindowMode.Background))
                    v.HushedAt ??= now;
            }
        }
    }

    public void Play(SoundPlay play, long? stepTag = null)
    {
        ArgumentNullException.ThrowIfNull(play);
        double now = _seconds();
        TickAt(now);
        if (!AllowsInWindow(play.Name, WindowMode)) return;
        double master = double.IsFinite(MasterGain) ? Math.Clamp(MasterGain, 0.0, 1.0) : 0.0;
        if (master <= 0.0 || play.Level <= 0.0) return;

        if (play.Delay > 1e-6)
        {
            _pending.Add(new PendingPlay(now + play.Delay, play, stepTag));
            return;
        }

        StartVoice(play, Math.Clamp(play.Level * master, 0.0, 1.0), stepTag, now);
    }

    public void CancelFromStep(long minStepTag)
    {
        if (minStepTag == long.MinValue) _pending.RemoveAll(p => p.StepTag != null);
        else _pending.RemoveAll(p => p.StepTag is long tag && tag >= minStepTag);
    }

    public void Hush()
    {
        double now = _seconds();
        _pending.Clear();
        for (int i = 0; i < MaxVoices; i++)
        {
            if (_voices[i].Active) _voices[i].HushedAt ??= now;
        }
    }

    public void StopAll()
    {
        _pending.Clear();
        for (int i = 0; i < MaxVoices; i++)
        {
            if (_voices[i].Active) StopVoice(_voices[i]);
        }
    }

    public void Tick() => TickAt(_seconds());

    private void TickAt(double now)
    {
        for (int i = 0; i < MaxVoices; i++)
        {
            VoiceState v = _voices[i];
            if (!v.Active) continue;
            if (now >= v.EndsAt - 1e-9)
            {
                StopVoice(v);
                continue;
            }
            double mul = 1.0;
            if (v.HushedAt is double hushedAt)
            {
                double elapsed = now - hushedAt;
                if (elapsed >= HushStopSeconds - 1e-9)
                {
                    StopVoice(v);
                    continue;
                }
                mul *= HushGain(elapsed);
            }
            if (v.TailCutAt is double cutAt)
            {
                double tail = SoundSet.TurnTailGain(now - cutAt);
                if (tail <= 1e-4)
                {
                    StopVoice(v);
                    continue;
                }
                mul *= tail;
            }
            double nextGain = Math.Clamp(v.BaseLevel * mul, 0.0, 1.0);
            if (Math.Abs(nextGain - v.CurrentGain) > 1e-6)
            {
                v.CurrentGain = nextGain;
                OnGain?.Invoke(v);
            }
        }

        if (_pending.Count == 0) return;
        double master = double.IsFinite(MasterGain) ? Math.Clamp(MasterGain, 0.0, 1.0) : 0.0;
        for (int i = 0; i < _pending.Count; )
        {
            PendingPlay p = _pending[i];
            if (p.DueAt > now + 1e-9) { i++; continue; }
            _pending.RemoveAt(i);
            if (master > 0.0 && AllowsInWindow(p.Play.Name, WindowMode))
            {
                double gain = Math.Clamp(p.Play.Level * master, 0.0, 1.0);
                if (gain > 0.0) StartVoice(p.Play, gain, p.StepTag, now);
            }
        }
    }

    private void StartVoice(SoundPlay play, double baseGain, long? stepTag, double now)
    {
        if (play.Name == "turn" && play.CutsPrevious != null)
        {
            for (int i = 0; i < MaxVoices; i++)
            {
                if (_voices[i].Active && _voices[i].Name == "turn" && _voices[i].TailCutAt == null)
                    _voices[i].TailCutAt = now;
            }
        }

        int slot = ChooseSlot();
        if (slot < 0) return;
        if (_voices[slot].Active) StopVoice(_voices[slot]);

        VoiceState v = _voices[slot];
        v.Active = true;
        v.Order = ++_nextOrder;
        v.Name = play.Name;
        v.File = play.File;
        v.Variant = play.Variant;
        v.Bus = BusOf(play.Pan);
        v.Pitch = play.Pitch;
        v.BaseLevel = baseGain;
        v.CurrentGain = baseGain;
        v.StartedAt = now;
        v.EndsAt = now + Math.Max(0.001, (play.Ms / 1000.0) / Math.Max(0.1, play.Pitch));
        v.TailCutAt = null;
        v.HushedAt = null;
        v.StepTag = stepTag;
        OnStart?.Invoke(v);
    }

    private int ChooseSlot()
    {
        for (int i = 0; i < MaxVoices; i++)
            if (!_voices[i].Active) return i;

        int bestFrequent = -1;
        long oldestFrequent = long.MaxValue;
        for (int i = 0; i < MaxVoices; i++)
        {
            if (_voices[i].IsFrequent && _voices[i].Order < oldestFrequent)
            {
                oldestFrequent = _voices[i].Order;
                bestFrequent = i;
            }
        }
        if (bestFrequent >= 0) return bestFrequent;

        int bestNonReward = -1;
        long oldestNonReward = long.MaxValue;
        for (int i = 0; i < MaxVoices; i++)
        {
            if (!_voices[i].IsReward && _voices[i].Order < oldestNonReward)
            {
                oldestNonReward = _voices[i].Order;
                bestNonReward = i;
            }
        }
        return bestNonReward;
    }

    private void StopVoice(VoiceState v)
    {
        v.Active = false;
        v.CurrentGain = 0.0;
        v.TailCutAt = null;
        v.HushedAt = null;
        OnStop?.Invoke(v);
    }
}
