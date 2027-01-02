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
public sealed record OwnPress(string Key, Binding Binding, Sight Seen)
{
    /// <summary>The turn that a held seat's key or Enter in Local asked for; its row does not run by itself then.</summary>
    public MenuTurn? Turn { get; init; }
    /// <summary>The row takes the piece that a click on its way will pick, so it waits for that click's answer.</summary>
    public bool Picks { get; init; }
    /// <summary>What waited is sent at once, so this turn has no sweep.</summary>
    public bool Still { get; init; }
}

/// <summary>A turn of the menu by a key. <c>Revision</c> is the session's state that it was checked at, if it was.</summary>
public sealed record MenuTurn(int Cap, int Item, string? Revision, UserEvent Asked);

/// <summary>One key event for the session. <c>Row</c> is the row that the window's key map gives a press, if any.</summary>
public readonly record struct MotionKey(string Code, string Chord, bool Pressed, bool Echo, long Qpc, PressFacts Facts = default, string? Row = null)
{
    public OwnPress? Own { get; init; }
    /// <summary>A turning key that was pressed while a click was on its way turns the cap of that click: how many clicks there were.</summary>
    public int? OfClick { get; init; }
    /// <summary>The press takes what a click on its way will pick, so it waits for that click's answer.</summary>
    public bool Picks => Own is { Picks: true } || OfClick != null;
    /// <summary>The second key of the session's group (<see cref="KeyGroup"/>).</summary>
    public bool Second { get; init; }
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

// The one place where a press waits: behind a turn that still runs, a key without its answer, or a click without its pick. Each
// press leaves it once: it is sent in its order (Drain, Flush), or it is given back to the caller, which says why nothing came of
// it (DropUnfinished, Forget). Only the input waits. The caller delivers each event and starts a sweep only for a committed twist
// it can draw.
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
    /// <summary>A click on the picture has no answer yet. A press that takes what it picks stays here until then, and with it
    /// what was pressed after it.</summary>
    public bool Clicking { get; set; }
    /// <summary>A press from here has its turn just now. What waits behind it stays there, whatever its row asks for.</summary>
    public bool Sending { get; private set; }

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
        if (key is { Pressed: true, Picks: true })
        {
            pending.Enqueue(key);
            Enqueued++;
            return true;
        }
        // A release can arrive after its modifiers were released, and repeats follow the held physical key. A release
        // goes where its press went: its own chord can be a commit key of another place.
        bool headKey = held.Contains(key.Code) || (key.Pressed && ChangesHead(key.Chord, key.Facts.InEditor));
        // K2 P4-02: the window's own commit key is one too, whichever chord the solver gave it.
        headKey |= key.Pressed && key.Own is { } own && (own.Turn != null || Presses.Commits(own.Binding.Command));
        // A key that changes the preview would take away what a commit key waiting here saw, so it keeps its place too. So does
        // every key of the preview that the window runs itself: a step of the scrub changes what a commit takes.
        // The session's group of two keys keeps its place as well: a turn that was pressed before it would only end it.
        headKey |= key.Pressed && PendingPresses > 0 && (key.Own != null || ChangesPreview(key) || key.Second || key.Chord == KeyGroup.First);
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
        while (Active is null && !Waiting && pending.TryPeek(out var next) && !(Clicking && next.Picks)) Send(pending.Dequeue(), send);
        if (Active is null && !Waiting) lastQueuedSeconds = null;
    }

    public void Flush(Action<MotionKey> sendStatic)
    {
        Active = null;
        while (pending.TryDequeue(out var key)) Send(key, sendStatic);
        lastQueuedSeconds = null;
    }

    /// <summary>What waits was pressed before a row that is asked for now, so the caller sends it first. A press that has its turn
    /// just now asked for the row itself, and what waits behind it stays there.</summary>
    public void First(Action send)
    {
        if (!Sending) send();
    }

    private void Send(MotionKey key, Action<MotionKey> send)
    {
        bool before = Sending;
        Sending = true;
        try { send(key); }
        finally { Sending = before; }
    }

    /// <summary>K2 P4-09: the window lost the focus or closes. A press that the solver finished and that only waited for a
    /// running turn stays and is sent (ADR-D01.55). One whose release has not come is dropped with its repeats: the key is
    /// only held, and its release will not arrive here. The answer is the presses that were dropped.</summary>
    public IReadOnlyList<MotionKey> DropUnfinished()
    {
        MotionKey[] waiting = pending.ToArray();
        var dropped = new List<MotionKey>();
        pending.Clear();
        for (int i = 0; i < waiting.Length; i++)
        {
            MotionKey key = waiting[i];
            if (!key.Pressed || key.Picks || waiting.Skip(i + 1).Any(later => !later.Pressed && later.Code == key.Code)) pending.Enqueue(key);
            else if (!key.Echo) dropped.Add(key);
        }
        return dropped;
    }

    // K2 P2: another solve is open. The keys that wait were pressed in the earlier one, so none is sent. The answer is these presses.
    public IReadOnlyList<MotionKey> Forget()
    {
        MotionKey[] dropped = pending.Where(key => key.Pressed && !key.Echo).ToArray();
        pending.Clear();
        held.Clear();
        lastQueuedSeconds = null;
        Waiting = Clicking = false;
        return dropped;
    }

    public const string Unfinished = "the window lost the focus while the key was down, so nothing was done; press it again";

    /// <summary>The line for the presses that were given back, by the names that stand on the keys, or null where there is none.</summary>
    public static string? Unsent(IReadOnlyList<MotionKey> presses, string why) => presses.Count == 0 ? null
        : string.Join(", ", presses.Select(key => key.Own?.Key ?? Keymap.CapName(key.Chord)).Distinct()) + ": " + why;

    public void ReleaseHeldKeys() => held.Clear();
}
