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
