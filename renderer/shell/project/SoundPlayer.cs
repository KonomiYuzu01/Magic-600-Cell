#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// The sound player of the window (SOUND.6, SOUND.7, SOUND.13, SOUND.16). Every <c>.ogg</c> file of the chosen style is read and
/// decoded once on a background thread when the style comes on (<see cref="AudioStreamOggVorbis.LoadFromBuffer"/>); nothing is
/// read or decoded on the window's thread or at a press. Up to 24 voices play through five panner buses at
/// <c>-.7, -.35, 0, .35, .7</c> into one <c>-1 dB</c> hard limiter bus; the device's loudness is never changed.
/// </summary>
internal sealed partial class SoundPlayer : Node, ISoundSink
{
    private const string LimiterBus = "SoundOut";
    private const double DevicePollSeconds = 1.5;
    private static readonly string[] PanBuses = { "SoundPan0", "SoundPan1", "SoundPan2", "SoundPan3", "SoundPan4" };

    private sealed record LoadedSet(string Id, SoundSetData Data, IReadOnlyDictionary<string, AudioStreamOggVorbis> Streams);

    private readonly SoundVoices _voices;
    private readonly SoundDeviceTracker _tracker;
    private readonly AudioStreamPlayer[] _players = new AudioStreamPlayer[SoundVoices.MaxVoices];
    private readonly ConcurrentDictionary<string, LoadedSet> _loaded = new(StringComparer.Ordinal);
    private readonly ConcurrentDictionary<string, byte> _loading = new(StringComparer.Ordinal);
    private readonly ConcurrentQueue<string> _warnings = new();
    private readonly HashSet<string> _loggedMissing = new(StringComparer.Ordinal);

    private LoadedSet? _activeLoaded;
    private string _activeSetId = "";
    private double _nextDevicePoll;
    private bool _busesReady;
    private bool _windowFocused = true;
    private bool _writingMedia;

    public SoundPlayer()
    {
        Name = "SoundPlayer";
        ProcessMode = ProcessModeEnum.Always;
        _voices = new SoundVoices(() => Time.GetTicksMsec() / 1000.0);
        _tracker = new SoundDeviceTracker(SelectOutputDevice);
        _voices.OnStart = StartPlayer;
        _voices.OnGain = GainPlayer;
        _voices.OnStop = StopPlayer;

        for (int i = 0; i < SoundVoices.MaxVoices; i++)
        {
            var player = new AudioStreamPlayer
            {
                Name = "Voice" + i,
                MaxPolyphony = 1,
                Bus = PanBuses[2],
            };
            _players[i] = player;
            AddChild(player);
        }
    }

    public event Action? DeviceChanged;

    public SoundDeviceTracker Tracker => _tracker;
    public SoundWindowMode WindowMode => _voices.WindowMode;
    SoundSetData? ISoundSink.Set => _voices.Set;
    public double MasterGain { set => _voices.MasterGain = value; }

    public override void _Ready()
    {
        _writingMedia = DetectWritingMedia();
        try { _windowFocused = DisplayServer.WindowIsFocused(); }
        catch { _windowFocused = true; }
        EnsureBuses();
        PollDevices();
        _voices.SetWindowMode(CurrentWindowMode());
    }

    public override void _ExitTree() => StopAll();

    public override void _Notification(int what)
    {
        if (what == NotificationApplicationFocusIn || what == NotificationWMWindowFocusIn)
        {
            _windowFocused = true;
            _voices.SetWindowMode(CurrentWindowMode());
        }
        else if (what == NotificationApplicationFocusOut || what == NotificationWMWindowFocusOut)
        {
            _windowFocused = false;
            _voices.SetWindowMode(CurrentWindowMode());
        }
        else if (what == NotificationWMCloseRequest || what == NotificationPredelete)
        {
            StopAll();
        }
    }

    public override void _Process(double delta)
    {
        FlushLoaded();
        _voices.SetWindowMode(CurrentWindowMode());
        if (_voices.IsBusy) _voices.Tick();

        double now = Time.GetTicksMsec() / 1000.0;
        if (now >= _nextDevicePoll)
        {
            _nextDevicePoll = now + DevicePollSeconds;
            PollDevices();
        }
    }

    /// <summary>Switches to the sound set of the active style (or <c>graphite</c>/<c>paper</c> by theme when <c>plain</c> is on),
    /// hushing active voices on change and decoding the set's <c>.ogg</c> files once off the window's thread.</summary>
    public void SetStyle(string designFolder, string styleId, string themeId, string? explicitSounds = null)
    {
        string targetId = ResolveSetId(designFolder, styleId, themeId, explicitSounds);
        if (targetId != _activeSetId)
        {
            bool hadPrevious = _activeSetId.Length > 0;
            _activeSetId = targetId;
            _activeLoaded = null;
            _voices.Set = null;
            if (hadPrevious) _voices.Hush();
        }

        if (_loaded.TryGetValue(targetId, out LoadedSet? cached))
        {
            _activeLoaded = cached;
            _voices.Set = cached.Data;
            return;
        }

        if (_loading.TryAdd(targetId, 0))
        {
            string root = designFolder;
            Task.Run(() => DecodeSetInBackground(root, targetId));
        }
    }

    public void Play(SoundPlay play, long? stepTag = null)
    {
        FlushLoaded();
        _voices.SetWindowMode(CurrentWindowMode());
        _voices.Play(play, stepTag);
    }

    public void CancelFromStep(long minStepTag) => _voices.CancelFromStep(minStepTag);

    public void Hush() => _voices.Hush();

    public void StopAll()
    {
        _voices.StopAll();
        for (int i = 0; i < _players.Length; i++)
        {
            AudioStreamPlayer p = _players[i];
            if (IsInstanceValid(p) && p.Playing) p.Stop();
        }
    }

    public SoundWindowMode CurrentWindowMode()
    {
        if (_writingMedia) return SoundWindowMode.WritingMedia;
        try
        {
            if (DisplayServer.WindowGetMode() == DisplayServer.WindowMode.Minimized)
                return SoundWindowMode.Minimized;
        }
        catch { }
        return _windowFocused ? SoundWindowMode.Front : SoundWindowMode.Background;
    }

    private static string ResolveSetId(string designFolder, string styleId, string themeId, string? explicitSounds)
    {
        if (!string.IsNullOrWhiteSpace(explicitSounds) && HasSoundsFile(designFolder, explicitSounds))
            return explicitSounds;
        if (!string.IsNullOrWhiteSpace(styleId) && styleId != PlainStyle.Id && HasSoundsFile(designFolder, styleId))
            return styleId;
        string fallback = string.Equals(themeId, "paper", StringComparison.OrdinalIgnoreCase) ? "paper" : "graphite";
        return HasSoundsFile(designFolder, fallback) ? fallback : "graphite";
    }

    private static bool HasSoundsFile(string designFolder, string setId) =>
        File.Exists(Path.Combine(designFolder, "styles", setId, "sounds.json"));

    private void DecodeSetInBackground(string designFolder, string setId)
    {
        try
        {
            string setDir = Path.Combine(designFolder, "styles", setId);
            string jsonPath = Path.Combine(setDir, "sounds.json");
            if (!File.Exists(jsonPath))
            {
                _warnings.Enqueue($"style {setId} has no sounds.json");
                return;
            }
            SoundSetData data = SoundSetData.Read(File.ReadAllText(jsonPath));
            var streams = new Dictionary<string, AudioStreamOggVorbis>(StringComparer.Ordinal);
            foreach (SoundClip clip in data.Sounds.Values.SelectMany(entry => entry.Files))
            {
                if (streams.ContainsKey(clip.File)) continue;
                string filePath = Path.Combine(setDir, clip.File.Replace('/', Path.DirectorySeparatorChar));
                if (!File.Exists(filePath))
                {
                    _warnings.Enqueue($"style {setId} has no sound file {clip.File}");
                    continue;
                }
                byte[] bytes = File.ReadAllBytes(filePath);
                AudioStreamOggVorbis? stream = AudioStreamOggVorbis.LoadFromBuffer(bytes);
                if (stream != null)
                {
                    stream.Loop = false;
                    streams[clip.File] = stream;
                }
                else
                {
                    _warnings.Enqueue($"style {setId} could not decode {clip.File}");
                }
            }
            _loaded[setId] = new LoadedSet(setId, data, streams);
        }
        catch (Exception ex)
        {
            _warnings.Enqueue($"style {setId} sounds could not be loaded: {ex.Message}");
        }
        finally
        {
            _loading.TryRemove(setId, out _);
        }
    }

    private void FlushLoaded()
    {
        while (_warnings.TryDequeue(out string? warning))
        {
            if (_loggedMissing.Add(warning)) GD.PushWarning(warning);
        }
        if (_activeLoaded == null && _activeSetId.Length > 0 && _loaded.TryGetValue(_activeSetId, out LoadedSet? ready))
        {
            _activeLoaded = ready;
            _voices.Set = ready.Data;
        }
    }

    private void EnsureBuses()
    {
        if (_busesReady) return;
        _busesReady = true;
        try
        {
            int lim = AudioServer.GetBusIndex(LimiterBus);
            if (lim < 0)
            {
                lim = AudioServer.BusCount;
                AudioServer.AddBus(lim);
                AudioServer.SetBusName(lim, LimiterBus);
                AudioServer.SetBusSend(lim, "Master");
                AudioServer.SetBusVolumeDb(lim, 0f);
                AudioServer.AddBusEffect(lim, new AudioEffectHardLimiter { CeilingDb = (float)SoundVoices.LimiterCeilingDb });
            }
            for (int i = 0; i < PanBuses.Length; i++)
            {
                int bus = AudioServer.GetBusIndex(PanBuses[i]);
                if (bus < 0)
                {
                    bus = AudioServer.BusCount;
                    AudioServer.AddBus(bus);
                    AudioServer.SetBusName(bus, PanBuses[i]);
                    AudioServer.SetBusSend(bus, LimiterBus);
                    AudioServer.SetBusVolumeDb(bus, 0f);
                    AudioServer.AddBusEffect(bus, new AudioEffectPanner { Pan = (float)SoundVoices.BusPans[i] });
                }
            }
        }
        catch (Exception ex)
        {
            if (_loggedMissing.Add("buses")) GD.PushWarning($"audio buses could not be set up: {ex.Message}");
        }
    }

    private void PollDevices()
    {
        try
        {
            string driver = AudioServer.GetDriverName();
            string[] devices = AudioServer.GetOutputDeviceList();
            if (_tracker.Poll(driver, devices)) Safe.Raise(DeviceChanged);
        }
        catch
        {
            if (_tracker.Poll("Dummy", Array.Empty<string>())) Safe.Raise(DeviceChanged);
        }
    }

    private static bool SelectOutputDevice(string device)
    {
        AudioServer.OutputDevice = device;
        return !string.Equals(AudioServer.GetDriverName(), "Dummy", StringComparison.OrdinalIgnoreCase);
    }

    private static bool DetectWritingMedia()
    {
        if (!string.IsNullOrEmpty(System.Environment.GetEnvironmentVariable("M600_FRAME_PICTURE")))
            return true;
        try
        {
            if (OS.HasFeature("movie")) return true;
            if (OS.GetCmdlineArgs().Any(arg => arg.StartsWith("--write-movie", StringComparison.Ordinal))) return true;
            if (OS.GetCmdlineUserArgs().Any(arg => arg.StartsWith("--write-movie", StringComparison.Ordinal))) return true;
        }
        catch { }
        return false;
    }

    private void StartPlayer(VoiceState v)
    {
        if (!_tracker.HasDevice || _activeLoaded == null) return;
        if (!_activeLoaded.Streams.TryGetValue(v.File, out AudioStreamOggVorbis? stream))
        {
            string key = _activeLoaded.Id + ":" + v.File;
            if (_loggedMissing.Add(key)) GD.PushWarning($"style {_activeLoaded.Id} has no decoded sound {v.File}");
            return;
        }
        AudioStreamPlayer player = _players[v.Slot];
        if (!IsInstanceValid(player)) return;
        try
        {
            if (player.Playing) player.Stop();
            player.Stream = stream;
            player.Bus = _busesReady ? PanBuses[Math.Clamp(v.Bus, 0, PanBuses.Length - 1)] : "Master";
            player.PitchScale = (float)Math.Clamp(v.Pitch, 0.5, 2.0);
            player.VolumeDb = (float)SoundVoices.LinearToDb(v.CurrentGain);
            player.Play();
        }
        catch
        {
            PollDevices();
        }
    }

    private void GainPlayer(VoiceState v)
    {
        AudioStreamPlayer player = _players[v.Slot];
        if (IsInstanceValid(player) && player.Playing)
            player.VolumeDb = (float)SoundVoices.LinearToDb(v.CurrentGain);
    }

    private void StopPlayer(VoiceState v)
    {
        AudioStreamPlayer player = _players[v.Slot];
        if (IsInstanceValid(player) && player.Playing)
            player.Stop();
    }
}
