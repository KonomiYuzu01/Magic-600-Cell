using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The core's calls on its table of panes, each with the host's answer. Only <see cref="ViewSeats"/> makes them.</summary>
internal interface IPaneCalls
{
    int Set(uint pane, ulong view, PaneRect at, uint style);
    int Flags(uint pane, uint flags);
    int Record(uint pane, string view);
    int Clear(uint pane);
    string Error();
}

/// <summary>One opening that the core draws in. At is in the window's pixels, Record names the past state that a pane shows instead of the present one.</summary>
internal sealed record ViewSeat(string Name, ulong View, PaneRect At, uint StyleSlot, uint Flags = 0, string? Record = null) : IViewSeat
{
    private readonly PartOutline? outline;
    /// <summary>The whole of the opening, where a style gives it no line of its own.</summary>
    public PartOutline Outline { get => outline ?? PartOutline.Box(new PartSize(At.Width, At.Height)); init => outline = value; }
}

/// <summary>What became of a wish for further openings: they have their panes, or why none of them has one.</summary>
internal enum SeatAnswer { Taken, NoPane, Outside, Overlaps }

/// <summary>
/// The one table of the core's panes. The core has four, never two over each other: Global and Local, whole or in two halves, come
/// first; the preview, the past view and the own view ask for what is left, in that order. At each step of the window Begin says where
/// the pair is, each further view asks, and Lay brings the core's table to it: with one call where one is missing, and with none where
/// nothing is another. Nobody else sets, flags or clears a pane, so no view's pane is cleared while another still counts on it.
/// </summary>
internal sealed class ViewSeats
{
    /// <summary>What the panes of the pair depend on besides their places.</summary>
    internal readonly record struct Halves(bool Split, bool Raw, bool Antipode);
    private sealed record Wish(string Owner, IReadOnlyList<ViewSeat> Seats, Action<string>? Refused)
    {
        public bool Same(Wish other) => Owner == other.Owner && Seats.Count == other.Seats.Count && Seats.Zip(other.Seats).All(two => (two.First.Name, two.First.View, two.First.At, two.First.StyleSlot, two.First.Flags, two.First.Record)
            == (two.Second.Name, two.Second.View, two.Second.At, two.Second.StyleSlot, two.Second.Flags, two.Second.Record));
    }

    // Asked at this step, in the window's pixels.
    private PaneRect room;
    private PaneRect? local;
    private Halves halves;
    private uint wanted;
    // Global, Local while it is drawn, and those of the further views.
    private readonly List<PaneRect> openings = new();
    private readonly List<Wish> wishes = new();
    // As the core has it. An empty rectangle is no pane.
    private (PaneRect Global, PaneRect Local, Halves Halves) laid;
    private readonly List<(Wish Wish, uint First)> stands = new();
    private readonly HashSet<string> waits = new(StringComparer.Ordinal);
    // The flags that each pane of the pair has by itself, in the order of the panes.
    private readonly List<uint> pair = new();
    // The owners whose view is another one since then; and whether a call failed half way.
    private readonly HashSet<string> forgotten = new(StringComparer.Ordinal);
    private bool broken;

    // ----- a step of the window -----

    /// <summary>`flags` is what both views of the pair draw beside the state: 0, or the preview that stands in them (HostLibrary.PanePreview,
    /// and PanePreviewBefore for its first picture).</summary>
    public void Begin(PaneRect window, PaneRect global, PaneRect? other, Halves how, uint flags = 0)
    {
        (room, local, halves, wanted) = (window, other, how, flags);
        wishes.Clear(); openings.Clear(); openings.Add(global);
        if (other is { } one) openings.Add(one);
    }

    /// <summary>How many panes the pair and those who asked before take.</summary>
    public int Taken => openings.Count + (local != null && (halves.Raw ? halves.Antipode : halves.Split) ? 1 : 0);

    /// <summary>A further view asks for its openings: it gets all of them or none. `refused` hears why the host has no picture for one yet.</summary>
    public SeatAnswer Ask(string owner, IReadOnlyList<ViewSeat> seats, Action<string>? refused = null)
    {
        if (Taken + seats.Count > ViewPanes.MaxPanes) return SeatAnswer.NoPane;
        if (seats.Any(seat => !ViewPanes.Inside(room, seat.At))) return SeatAnswer.Outside;
        for (int i = 0; i < seats.Count; i++)
            if (openings.Any(at => at.Overlaps(seats[i].At)) || seats.Take(i).Any(seat => seat.At.Overlaps(seats[i].At))) return SeatAnswer.Overlaps;
        openings.AddRange(seats.Select(seat => seat.At));
        wishes.Add(new Wish(owner, seats, refused));
        return SeatAnswer.Taken;
    }

    /// <summary>The core's surface over all openings, in the window's pixels. The core has no surface under a least size (SA2_MIN_TEXTURE_PX): for
    /// openings that are lower or narrower it is larger than they are, and the frame covers the rest. Each view keeps its opening as its pane.</summary>
    public PaneRect Surface
    {
        get
        {
            PaneRect all = openings[0];
            foreach (PaneRect at in openings)
            {
                int left = Math.Min(all.X, at.X), top = Math.Min(all.Y, at.Y);
                all = new PaneRect(left, top, Math.Max(all.Right, at.Right) - left, Math.Max(all.Bottom, at.Bottom) - top);
            }
            return ViewPanes.AtLeast(all, ViewPanes.LeastSurface);
        }
    }

    /// <summary>Global and Local in the surface's pixels while Local is drawn, and null while Global stands alone.</summary>
    public PaneLayout? Pair
    {
        get
        {
            if (local is not { } other) return null;
            PaneRect surface = Surface;
            return new PaneLayout(surface, new PaneSpec[] { new("Global", openings[0].Offset(-surface.X, -surface.Y)), new("Local", other.Offset(-surface.X, -surface.Y)) });
        }
    }

    // ----- the core's table -----

    /// <summary>
    /// Brings the core's table to what was asked. Without Local and further views there is no pane, and the core draws one view. The panes of
    /// Local come from `halvesOf`, in the window's pixels, which is asked only where the table is made anew. True where it was.
    /// </summary>
    public bool Lay(IPaneCalls core, ViewSeat main, Func<IReadOnlyList<ViewSeat>> halvesOf)
    {
        PaneRect surface = Surface; bool panes = local != null || wishes.Count > 0 || wanted != 0 || surface != openings[0];
        var asked = (panes ? openings[0] : default, local ?? default, halves);
        if (!broken && forgotten.Count == 0 && laid == asked && stands.Count == wishes.Count && stands.Zip(wishes).All(two => two.First.Wish.Same(two.Second)))
        {
            foreach (var (wish, first) in stands.ToArray()) if (waits.Contains(wish.Owner)) Put(core, surface, wish, first);
            Mark(core);
            return false;
        }
        // The fourth pane is only ever a further view's.
        bool all = wishes.Count > 0 || stands.Count > 0 || broken;
        broken = true;
        for (uint pane = 0; pane < (all ? 4 : 3); pane++) Need(core, "m6h_clear_pane", core.Clear(pane));
        stands.Clear(); waits.Clear(); forgotten.Clear(); pair.Clear(); PairFlags = 0;
        uint next = 0;
        if (panes)
        {
            foreach (ViewSeat seat in local == null ? new[] { main } : halvesOf().Prepend(main))
            {
                Need(core, "m6h_set_pane", core.Set(next, seat.View, seat.At.Offset(-surface.X, -surface.Y), seat.StyleSlot));
                if (seat.Flags != 0) Need(core, "m6h_set_pane_flags", core.Flags(next, seat.Flags));
                pair.Add(seat.Flags); next++;
            }
            foreach (Wish wish in wishes)
            {
                stands.Add((wish, next)); Put(core, surface, wish, next);
                next += (uint)wish.Seats.Count;
            }
        }
        (laid, broken) = (asked, false);
        Mark(core);
        return true;
    }

    // A preview in the two views takes no pane and moves none: only the flags of their panes are another. Both have it or neither, since a
    // view that shows the state beside one that shows the preview would be taken for it. Where the host has no picture for it yet, both keep
    // the state's and are asked again at each step.
    private void Mark(IPaneCalls core)
    {
        if (PairFlags == wanted) return;
        uint had = PairFlags; PairFlags = 0; broken = true;
        bool all = true; for (uint pane = 0; all && pane < pair.Count; pane++) all = core.Flags(pane, pair[(int)pane] | wanted) == Ok;
        if (all) PairFlags = wanted;
        else if (wanted == 0) throw new InvalidOperationException($"m6h_set_pane_flags answered: {core.Error()}");
        else for (uint pane = 0; pane < pair.Count; pane++) Need(core, "m6h_set_pane_flags", core.Flags(pane, pair[(int)pane]));
        broken = false;
    }

    // The host has a picture for a further view only when it is ready: not between a commit and the first frame of the new state, and not for
    // a state that it is still working out. Such a pane stays empty and is asked again at each step, and the step itself goes on: a frame has
    // to be drawn, or the new state never comes.
    private void Put(IPaneCalls core, PaneRect surface, Wish wish, uint first)
    {
        waits.Remove(wish.Owner);
        foreach (ViewSeat seat in wish.Seats)
        {
            uint pane = first++;
            Need(core, "m6h_set_pane", core.Set(pane, seat.View, seat.At.Offset(-surface.X, -surface.Y), seat.StyleSlot));
            if ((seat.Flags == 0 || core.Flags(pane, seat.Flags) == Ok) && (seat.Record == null || core.Record(pane, seat.Record) == Ok)) continue;
            Need(core, "m6h_clear_pane", core.Clear(pane));
            waits.Add(wish.Owner);
            wish.Refused?.Invoke(core.Error());
        }
    }

    private const int Ok = 0;
    private static void Need(IPaneCalls core, string name, int code) { if (code != Ok) throw new InvalidOperationException($"{name} answered {code}: {core.Error()}"); }

    /// <summary>Local has another shape: the next step lays the table anew.</summary>
    public void Stale() => laid = (default, default, laid.Halves);

    /// <summary>The view that the owner's pane showed is another one now, or gone: the next step lays the table anew.</summary>
    public void Forget(string owner) { if (stands.Any(one => one.Wish.Owner == owner)) forgotten.Add(owner); }

    // ----- what the core draws now -----

    /// <summary>What both views of the pair draw beside the state now: what Begin was given, or 0 while the host has no picture for it. The
    /// mark of a preview stands by this and not by what was wished.</summary>
    public uint PairFlags { get; private set; }

    /// <summary>Global's pane in the window's pixels, or an empty rectangle while the core draws one view.</summary>
    public PaneRect Global => laid.Global;
    public bool Split => laid.Halves.Split;
    /// <summary>Whether the owner has its panes, also where the host has no picture for one yet.</summary>
    public bool Has(string owner) => !forgotten.Contains(owner) && stands.Any(one => one.Wish.Owner == owner);
    /// <summary>Whether the pane of that name has its picture.</summary>
    public bool Shows(string name) => stands.Any(one => !waits.Contains(one.Wish.Owner) && !forgotten.Contains(one.Wish.Owner) && one.Wish.Seats.Any(seat => seat.Name == name));
    /// <summary>Whether the point, in the window's pixels, is in one of the owner's openings, and these have their pictures.</summary>
    public bool Shows(string owner, int x, int y) => !waits.Contains(owner) && Has(owner) && stands.Any(one => one.Wish.Owner == owner && one.Wish.Seats.Any(seat => seat.At.Contains(x, y)));
}
