using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// What stays from one layout of the window to the next (S5e). A control that is made again, or that is taken out of the window and put back,
// has each of its texts shaped again, and a room of them takes longer than a picture has.

/// <summary>For what something was made. It stays while that is the same, and is made anew for anything else.</summary>
public sealed class MadeFor
{
    private object?[]? of;
    /// <summary>How many times it was made so far.</summary>
    public int Times { get; private set; }

    /// <summary>Whether what was made before is right for these things too; if not, it is being made for them now. An object is the same only if it is that
    /// object: the tokens and the style never change, another choice is another object.</summary>
    public bool Stays(params object?[] now)
    {
        if (of != null && of.Length == now.Length && of.Zip(now).All(two => two.First is ValueType or string ? two.First.Equals(two.Second) : ReferenceEquals(two.First, two.Second))) return true;
        of = now; Times++; return false;
    }

    /// <summary>It is made anew the next time, whatever for.</summary>
    public void Goes() => of = null;
}

/// <summary>The parts of one seat: those in front, and behind them those that stood there before. One that leaves the front is hidden and stays, so a
/// room that was seen once is only shown again. It goes when another seat takes it, or when every text is another one anyway (<see cref="Clear"/>).</summary>
public sealed class SeatStand<T> where T : class
{
    private readonly List<T> front = new(), behind = new();
    private readonly Func<T, bool> here, hides; private readonly Action<T, bool> show; private readonly Action<T> enter, leave;
    /// <summary>How many parts came into this seat from elsewhere so far.</summary>
    public int Came { get; private set; }
    public IReadOnlyList<T> Front => front;
    public IReadOnlyList<T> Behind => behind;

    /// <param name="here">Whether a part still stands in this seat: another one may have taken it.</param>
    /// <param name="hides">Whether it may stay hidden here. A main view may not: the picture of the core lies under it.</param>
    public SeatStand(Func<T, bool> here, Func<T, bool> hides, Action<T, bool> show, Action<T> enter, Action<T> leave) => (this.here, this.hides, this.show, this.enter, this.leave) = (here, hides, show, enter, leave);

    public void Take(IReadOnlyList<T> now)
    {
        behind.RemoveAll(one => !here(one));
        foreach (T one in front.Where(one => !now.Contains(one) && here(one)).ToArray()) if (hides(one)) { show(one, false); behind.Add(one); } else leave(one);
        front.Clear(); front.AddRange(now);
        foreach (T one in now)
        {
            if (!here(one)) { enter(one); Came++; }
            behind.Remove(one); if (hides(one)) show(one, true);
        }
    }

    /// <summary>What is behind leaves the window.</summary>
    public void Clear() { foreach (T one in behind) if (here(one)) { leave(one); show(one, true); } behind.Clear(); }
}

/// <summary>A part that follows its model only where somebody sees it. Unseen, it is due: it follows in a quiet picture (<see cref="Quiet"/>), or at the
/// latest when it is shown again, before it is drawn. So no press pays for what nobody sees, and nothing old is ever shown.</summary>
public sealed class WhenSeen(Func<bool> seen, Action follow, Quiet? quiet = null)
{
    /// <summary>Its model is another one since it followed last.</summary>
    public bool Due { get; private set; }
    /// <summary>How many times it followed so far.</summary>
    public int Times { get; private set; }

    /// <summary>Its model changed.</summary>
    public void Told() { if (seen()) Now(); else { Due = true; quiet?.Wait(this); } }
    /// <summary>It was shown or hidden.</summary>
    public void Shown() { if (Due && seen()) Now(); }
    internal void Now() { Due = false; Times++; follow(); }
}

/// <summary>What can wait until nobody does anything: one part in a picture, the oldest first, and none for a while after each press.</summary>
public sealed class Quiet
{
    /// <summary>The window's own.</summary>
    public static Quiet Window { get; } = new();
    public const int Rest = 8;
    private readonly List<WhenSeen> waits = new();
    private int rests;

    public void Wait(WhenSeen one) { if (!waits.Contains(one)) waits.Add(one); }
    /// <summary>Somebody does something.</summary>
    public void Act() => rests = Rest;
    /// <summary>A picture that had nothing else to do.</summary>
    public void Picture()
    {
        if (waits.Count == 0) return; if (rests > 0) { rests--; return; }
        WhenSeen one = waits[0]; waits.RemoveAt(0); if (one.Due) one.Now();
    }
}

/// <summary>A row that the session wrote, and the first picture of what it made, are two pictures: each of them takes long by itself.</summary>
public sealed class OwnPicture
{
    private bool wrote, waited;
    public void Wrote() => wrote = true;
    /// <summary>Whether this picture takes the new state. One that wrote does not, and the one after it always does.</summary>
    public bool Takes() { bool waits = wrote && !waited; (wrote, waited) = (false, waits); return !waits; }
}
