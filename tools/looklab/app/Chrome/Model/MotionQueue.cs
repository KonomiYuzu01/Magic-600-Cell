using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;

namespace Magic600.Chrome;

/// <summary>What the solver had when a key went down (P4-02): the place with the keyboard focus, the preview on the
/// screen, and where a turn went (the host's M6H_ROUTE_*; 0 when nothing said it). The host's row M6hPressFacts, which
/// it writes at the press and takes with the key.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct PressFacts(uint Place, uint Screen, ulong Preview, uint Route = 0, uint Reserved = 0)
{
    /// <summary><see cref="Place"/>: the code editor (the host's M6H_FOCUS_EDITOR).</summary>
    public const uint Editor = 2;
    public bool InEditor => Place == Editor;
    /// <summary><see cref="Screen"/>: no preview, one that was shown for its time, or one that was not yet (the host's
    /// M6H_SCREEN_*).</summary>
    public const uint Nothing = 0, Shown = 1, Settling = 2;
    /// <summary>The preview that a presented frame showed, or 0.</summary>
    public ulong OnScreen => Screen == Nothing ? 0 : Preview;
}

/// <summary>K2 P4-02: a key of the preview on the screen, whose row the window runs itself: the key's name, the row that it had
/// when it went down, and what the solver saw then. Among the session's keys it waits for its turn as they do.</summary>
public sealed record OwnPress(string Key, Binding Binding, Sight Seen);

/// <summary>One key event for the session. <c>Row</c> is the row that the window's key map gives a press, if any.</summary>
public readonly record struct MotionKey(string Code, string Chord, bool Pressed, bool Echo, long Qpc, PressFacts Facts = default, string? Row = null)
{
    public OwnPress? Own { get; init; }
}

public readonly record struct SweepTiming(string RowId, double Seconds, double FromTime = 0, float FromPhase = 0)
{
    public float Phase(double elapsed, double[] curve)
    {
        if (elapsed >= Seconds) return 1;
        if (elapsed <= FromTime) return FromPhase;
        double share = MotionTable.Ease(curve, (elapsed - FromTime) / (Seconds - FromTime));
        return (float)(FromPhase + (1 - FromPhase) * share);
    }
}

// Only the input waits. The caller delivers each event and starts a sweep only for a committed twist it can draw.
public sealed class MotionQueue
{
    public const double FrameSeconds = 1.0 / 60;
    private readonly Queue<MotionKey> pending = new();
    private readonly HashSet<string> held = new(StringComparer.Ordinal);
    private double? lastQueuedSeconds;

    public int Count => pending.Count;
    public int PendingPresses => pending.Count(key => key.Pressed && !key.Echo);
    public long Enqueued { get; private set; }
    public SweepTiming? Active { get; private set; }
    /// <summary>A sent head key awaits its commit answer (brief SF2): later head keys queue behind it as behind a
    /// running sweep, and the queue sends nothing until the answer arrives.</summary>
    public bool Waiting { get; set; }

    /// <summary>Whether a press can change the head, which depends on where it is made (ADR-D03.32): outside the editor
    /// Ctrl+Enter commits, and in it Ctrl+Shift+Enter does. The editor keeps every other key here for its text, and
    /// its Ctrl+Enter only previews.</summary>
    public static bool ChangesHead(string chord, bool inEditor) => inEditor ? chord is "Ctrl+Shift+Enter" : chord is
        "KeyJ" or "KeyK" or "KeyL" or "Shift+KeyJ" or "Shift+KeyK" or "Shift+KeyL" or
        "Ctrl+Enter" or "Ctrl+KeyZ" or "Ctrl+KeyY";

    /// <summary>Whether a press replaces or ends the preview and leaves the head as it is: the editor's Ctrl+Enter, the
    /// cancel key, which a text field keeps for its text, and a key of the solver's own for one of the two rows.</summary>
    public static bool ChangesPreview(MotionKey key) => key.Row is "operation.preview" or "operation.preview.cancel" ||
        key.Chord == (key.Facts.InEditor ? "Ctrl+Enter" : "Ctrl+Shift+Backspace");

    public bool TryQueue(MotionKey key, double queuedSeconds, double elapsed = 0, float drawnPhase = 0)
    {
        // A release can arrive after its modifiers were released, and repeats follow the held physical key. A release
        // goes where its press went: its own chord can be a commit key of another place.
        bool headKey = held.Contains(key.Code) || (key.Pressed && ChangesHead(key.Chord, key.Facts.InEditor));
        // K2 P4-02: the window's own commit key is one too, whichever chord the solver gave it.
        headKey |= key.Pressed && key.Own is { } own && Presses.Commits(own.Binding.Command);
        // A key that changes the preview would take away what a commit key waiting here saw, so it keeps its place too. So does
        // every key of the preview that the window runs itself: a step of the scrub changes what a commit takes.
        headKey |= key.Pressed && PendingPresses > 0 && (key.Own != null || ChangesPreview(key));
        if (!key.Pressed) held.Remove(key.Code);
        else if (headKey) held.Add(key.Code);
        if (!headKey || (Active is null && !Waiting && Count == 0)) return false;

        pending.Enqueue(key);
        Enqueued++;
        // Only a new press speeds the running sweep up: a release or a repeat keeps its place in the queue, so a
        // single tap's own release never shortens its sweep.
        if (key.Pressed && !key.Echo && Active is { RowId: MotionUses.JumbleSweep } current)
        {
            double seconds = Math.Min(current.Seconds, queuedSeconds);
            lastQueuedSeconds = seconds;
            Active = new SweepTiming(MotionUses.QueuedSweep, seconds, elapsed, drawnPhase);
        }
        return true;
    }

    public SweepTiming StartSweep(double seconds, double queuedSeconds)
    {
        var timing = new SweepTiming(MotionUses.JumbleSweep, seconds);
        if (lastQueuedSeconds.HasValue || PendingPresses > 0)
        {
            // Reduce the time above one frame on each sweep, including the last press taken from the queue.
            double faster = lastQueuedSeconds is double prior ? FrameSeconds + (prior - FrameSeconds) * .8 : queuedSeconds;
            lastQueuedSeconds = faster;
            timing = new SweepTiming(MotionUses.QueuedSweep, faster);
        }
        Active = timing;
        return timing;
    }

    public void EndSweep()
    {
        Active = null;
        if (Count == 0) lastQueuedSeconds = null;
    }

    public void Drain(Action<MotionKey> send)
    {
        while (Active is null && !Waiting && pending.TryDequeue(out var key)) send(key);
        if (Active is null && !Waiting) lastQueuedSeconds = null;
    }

    public void Flush(Action<MotionKey> sendStatic)
    {
        Active = null;
        while (pending.TryDequeue(out var key)) sendStatic(key);
        lastQueuedSeconds = null;
    }

    /// <summary>K2 P4-09: the window lost the focus or closes. A press that the solver finished and that only waited for a
    /// running turn stays and is sent (ADR-D01.55). One whose release has not come is dropped with its repeats: the key is
    /// only held, and its release will not arrive here.</summary>
    public void DropUnfinished()
    {
        MotionKey[] waiting = pending.ToArray();
        pending.Clear();
        for (int i = 0; i < waiting.Length; i++)
        {
            MotionKey key = waiting[i];
            if (!key.Pressed || waiting.Skip(i + 1).Any(later => !later.Pressed && later.Code == key.Code)) pending.Enqueue(key);
        }
    }

    // K2 P2: another solve is open. The keys that wait were pressed in the earlier one, so none is sent.
    public void Forget()
    {
        pending.Clear();
        lastQueuedSeconds = null;
        Waiting = false;
    }

    public void ReleaseHeldKeys() => held.Clear();
}
