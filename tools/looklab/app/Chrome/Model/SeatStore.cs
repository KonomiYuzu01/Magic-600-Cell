using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>A style in a room, with Jumble on or off: each has what the person opened, chose and dragged in it.</summary>
public readonly record struct SeatsAt(string Style, string Room, bool Jumble);

/// <summary>What the seats get once the plan of another stay stands: what was kept, and what the person did elsewhere in the same room since.</summary>
public sealed record SeatsTurn(SeatsKept Kept, IReadOnlyList<(string Part, bool Open)> Since, string? Pulled, bool First)
{
    public void Give(Seating seating) { seating.Back(Kept); seating.Since(Since, Pulled); }
}

/// <summary>
/// The one store of what the person opened, chose and dragged (S5.12, S5.13), for each style, room and Jumble state. A stay in which they did nothing
/// changes nothing of it, so a style that was only looked at leaves the others as they were. What they opened or closed in one style is their
/// later word in the others too. A style that is seen for the first time has what was open in the one where they did something last, by its parts.
/// </summary>
public sealed class SeatStore
{
    private sealed record Stay(SeatsKept Kept, long Until);
    private sealed class Scene
    {
        public SeatsAt? Last;
        // The last word about each part, and when it was said.
        public readonly Dictionary<string, (long When, bool Open)> Acts = new(StringComparer.Ordinal);
    }
    private readonly Dictionary<SeatsAt, Stay> stays = new();
    private readonly Dictionary<(string Room, bool Jumble), Scene> scenes = new();
    private readonly SideSizes sizes;
    private readonly Dictionary<string, int> pulled = new(StringComparer.Ordinal);
    private long clock;
    private bool focusing;
    // How the seats stood when focus mode began, for as long as nothing else changes.
    private SeatsKept? before;
    // The room that stands in a window without seats, and what was on the screen when it came.
    private (string Room, IReadOnlyList<string> Seen)? plain;

    public SeatStore(SideSizes sizes) => this.sizes = sizes;

    /// <summary>The stay that stands, or null in a window without seats.</summary>
    public SeatsAt? At { get; private set; }

    // ----- what was opened and chosen -----

    private Scene? Known(SeatsAt at) => scenes.TryGetValue((at.Room, at.Jumble), out Scene? scene) && scene.Last != null ? scene : null;
    private static SeatsAt Other(SeatsAt at) => at with { Jumble = !at.Jumble };

    private void Goes(Seating seating)
    {
        var acts = seating.TakeActs(); if (At is not { } at) return;
        if (!scenes.TryGetValue((at.Room, at.Jumble), out Scene? scene)) scenes[(at.Room, at.Jumble)] = scene = new();
        foreach (var (part, open) in acts) scene.Acts[part] = (++clock, open);
        if (acts.Count == 0 && scene.Last != null) return;
        stays[at] = new(seating.Keep(), clock); scene.Last = at;
    }

    /// <summary>Another style, room, Jumble state or focus mode, before its plan is laid. Null: the seats go on as they are. Focus mode shows the views
    /// alone: what is done in it is no act, and the window stands afterwards as it stood.</summary>
    public SeatsTurn? Turn(Seating seating, SeatsAt to, bool focus)
    {
        if (At == to && focusing == focus) return null;
        SeatsAt? was = At; bool focused = focusing; SeatsKept? stood = before; before = null; pulled.Clear();
        if (was == null || focused) seating.TakeActs(); else Goes(seating);
        (At, focusing) = (to, focus);
        if (was == to && focus) { before = seating.Keep(); return null; }
        if (was == to && stood != null) return new(stood, Array.Empty<(string, bool)>(), null, false);
        // Jumble for the first time in this style and room: what stands goes on.
        if (!focus && !focused && was == Other(to) && Known(to) == null) return null;
        SeatsTurn? turn = Find(to) ?? Find(Other(to));
        if (turn == null) return new(SeatsKept.None, Array.Empty<(string, bool)>(), null, was != null && !focus);
        return focus ? new(turn.Kept with { Drawer = null, Pulled = null }, Array.Empty<(string, bool)>(), null, false) : turn;
    }

    private SeatsTurn? Find(SeatsAt at)
    {
        if (Known(at) is not { Last: { } last } scene) return null;
        bool own = stays.TryGetValue(at, out Stay? stay); stay ??= stays[last];
        var since = scene.Acts.Where(act => act.Value.When > stay.Until).OrderBy(act => act.Value.When).Select(act => (act.Key, act.Value.Open)).ToArray();
        // The drawer that they pulled out in the other style is out here too.
        return new(own ? stay.Kept : stay.Kept.Turned(), since, last == at ? null : stays[last].Kept.Pulled, false);
    }

    /// <summary>The seats go: the window stands as the solver arranged it.</summary>
    public void Leaves(Seating seating)
    {
        if (focusing) seating.TakeActs(); else Goes(seating);
        (At, focusing, before, plain) = (null, false, null, null); pulled.Clear();
    }

    /// <summary>A room stands in the window without seats, with these parts on the screen. Nobody opened them there.</summary>
    public void PlainShows(string room, IReadOnlyList<string> seen) { if (At == null && plain?.Room != room) plain = (room, seen); }

    /// <summary>The seats come, and these parts were on the screen. In a room that no style has shown yet they are what is open; else only what came on the
    /// screen since is another word.</summary>
    public void FromPlain(SeatsAt to, IReadOnlyList<string> open)
    {
        if (At != null) return;
        if ((Known(to) ?? Known(Other(to))) is { } scene)
        {
            if (plain is { } stood && stood.Room == to.Room) foreach (string part in open.Except(stood.Seen).Where(part => !FrameOwn.Is(part)).Reverse()) scene.Acts[part] = (++clock, true);
            return;
        }
        if (open.Count == 0) return;
        stays[to] = new(SeatsKept.None.After(open), clock); scenes[(to.Room, to.Jumble)] = new Scene { Last = to };
    }

    // ----- what was dragged -----

    /// <summary>The share that a node of the plan has by the person's hand, or 0 where they dragged nothing. The program keeps these with the other sizes.</summary>
    public int Share(string node) => pulled.TryGetValue(node, out int now) ? now : At is { } at ? sizes.Seat(at, node) : 0;

    /// <summary>A border is being dragged: so it stands until the drag ends.</summary>
    public void Pull(IReadOnlyList<(string Node, int Share)> to) { foreach (var (node, share) in to) pulled[node] = share; }

    /// <summary>The drag ended, and where the border stands is kept.</summary>
    public void Drop()
    {
        if (At is { } at && pulled.Count > 0) sizes.Drag(at, pulled.Select(one => (one.Key, one.Value)).ToArray());
        pulled.Clear();
    }
}
