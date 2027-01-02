using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// P11.5: small interface called by Settings' "Hear it". Another builder's player implements it;
// until then SilentSoundPreview does nothing and opens no sound device.
public interface ISoundPreview
{
    void Hear(SoundPlay play, int level);
}

public sealed class SilentSoundPreview : ISoundPreview
{
    public void Hear(SoundPlay play, int level) { }
}

// One cue shown in Settings under Sound and marks: its cue id, human label, explanation, the SoundSet name it plays,
// and whether it is on by default.
public sealed record SoundCueInfo(string Cue, string Name, string Explanation, string SoundName, bool DefaultOn);

// P11.5 / SOUND.15 / SOUND.16: chooses sound clips from Model/Style/SoundSet.cs when the solver presses "Hear it".
// Walks written lines on repeated presses, plays 8 notes for cue.twist, plays even when the cue switch is off, and
// calls ISoundPreview without ever opening an audio device.
public sealed class SoundHear
{
    public const int DefaultLevel = 7;
    public const int TwistPreviewNotes = 8;
    public const double TwistNoteGapSeconds = 0.14;

    public static readonly IReadOnlyList<SoundCueInfo> DefaultCues = Array.AsReadOnly(new SoundCueInfo[]
    {
        new("cue.twist", "Turn committed", "Sounds when a turn, undo, or redo commits. Hear it plays eight notes of the written line.", "turn", true),
        new("cue.jumble_twist", "Jumble turn", "Sounds when a Jumble turn or repair commits.", "turn", true),
        new("cue.whole", "Whole puzzle finished", "Sounds when the whole solve finishes.", "reward", true),
        new("cue.orbit", "Orbit finished", "Sounds when every piece of an orbit is home.", "reward", true),
        new("cue.milestone", "First piece or block", "Sounds when a first piece is placed, a block joins, or colours are restored.", "small-reward", true),
        new("cue.task", "Background job done", "Sounds when a background job finishes.", "done", true),
        new("cue.lock", "Lock set or opened", "Sounds when a lock is set or opened.", "lock", false),
        new("cue.next", "Next piece taken", "Sounds when Next becomes the Target.", "take", false),
        new("cue.strip", "Strip item changed", "Sounds when an item of the strip changes.", "take", false),
        new("cue.route", "Route switched", "Sounds when the input route switches.", "find", false),
        new("cue.preview", "Preview shown or dropped", "Sounds when a preview appears or is dropped.", "preview", false),
        new("cue.refused", "Command refused", "Sounds when an action cannot run.", "refuse", false),
    });

    private readonly Func<string, SoundSetData?> load;
    private readonly Func<double> seconds;
    private readonly ISoundPreview preview;
    private readonly Dictionary<string, SoundSet> sets = new(StringComparer.Ordinal);
    private readonly IReadOnlyList<SoundCueInfo> cues;

    public SoundHear(Func<string, SoundSetData?> load, Func<double> seconds, ISoundPreview? preview = null, IReadOnlyList<SoundCueInfo>? cues = null)
    {
        this.load = load;
        this.seconds = seconds;
        this.preview = preview ?? new SilentSoundPreview();
        this.cues = cues ?? DefaultCues;
    }

    public IReadOnlyList<SoundCueInfo> Cues => cues;

    // SOUND.16: plain takes graphite or paper by the theme's scheme; the swap "sounds" overrides the style.
    public static string EffectiveStyle(string styleId, string themeScheme, string? soundsSwap = null)
    {
        if (!string.IsNullOrEmpty(soundsSwap) && soundsSwap != PlainStyle.Id) return soundsSwap;
        if (!string.IsNullOrEmpty(styleId) && styleId != PlainStyle.Id) return styleId;
        return string.Equals(themeScheme, "light", StringComparison.OrdinalIgnoreCase) ? "paper" : "graphite";
    }

    private SoundSet? SetFor(string style)
    {
        if (sets.TryGetValue(style, out SoundSet? cached)) return cached;
        if (load(style) is not { } data) return null;
        return sets[style] = new SoundSet(data, seconds);
    }

    // Plays the cue's clip(s) at the set level, walking any written line, even when the cue's own switch is off (SOUND.15).
    public IReadOnlyList<SoundPlay> Hear(string cue, SoundChoice choice, string styleId, string themeScheme, string? soundsSwap = null)
    {
        string target = EffectiveStyle(styleId, themeScheme, soundsSwap);
        SoundSet? set = SetFor(target) ?? (target != "graphite" ? SetFor("graphite") : null);
        if (set == null) return Array.Empty<SoundPlay>();
        string soundName = cues.FirstOrDefault(c => c.Cue == cue)?.SoundName ?? (cue == "cue.twist" ? "turn" : "take");
        int level = choice.Level ?? DefaultLevel;
        int notes = cue == "cue.twist" ? TwistPreviewNotes : 1;
        var plays = new List<SoundPlay>(notes);
        for (int i = 0; i < notes; i++)
        {
            SoundPlay? chosen = set.Choose(soundName, new SoundOptions(Delay: i * TwistNoteGapSeconds));
            if (chosen == null) break;
            plays.Add(chosen);
            preview.Hear(chosen, level);
        }
        return plays;
    }
}
