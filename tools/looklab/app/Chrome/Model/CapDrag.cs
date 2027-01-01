using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// K2 P2 for P4's preview (the owner's pick H2.1 over ADR-D01.13 and ADR-D03.48): the held cap is turned by hand. Seven grips
// stand on it, its four corners and its three edges; a grip turns the cap about its own axis. The arc has a stop only where a
// legal turn exists. Letting go on a stop asks for the preview of that one turn; letting go anywhere else does nothing.
// Nothing here commits, chooses a turn or changes the puzzle: the only answer is a CapDrop, which names what to preview.
// Nothing shows this yet: the window gives it a source and a picture once the preview can take a single turn.
public sealed record CapStop(ulong Item, double Degrees);

// The turn that a drag was let go on: the cap, its turn and the revision that the solver dragged at. The degrees of its stop have the sign
// that the hand gave them (TurnWay.Degrees): a half turn ends at the same place both ways round, and is drawn the way the hand went.
public sealed record CapDrop(int Cap, CapStop Stop, ulong Revision);

// Who knows the legal turns. Null while they are not known at this revision; empty when the grip has none.
public interface ICapStops
{
    IReadOnlyList<CapStop>? Stops(int cap, int grip, ulong revision);
}

public sealed class CapDrag
{
    public const int Corners = 4, Edges = 3, Grips = Corners + Edges;
    // How near to a stop, in degrees, the hand is on it.
    public const double Reach = 12;

    private readonly ICapStops source;
    private double last;
    private ulong revision;

    public CapDrag(ICapStops source) { this.source = source; }

    public int? Cap { get; private set; }
    public int Grip { get; private set; }
    public bool Holds => Cap != null;
    // How far the hand has turned the cap since it took the grip, past half a turn too.
    public double Turned { get; private set; }

    // With Ctrl a drag pans, wherever it begins (B1.6), so it takes no grip.
    public static bool Begins(bool ctrl, int? grip) => !ctrl && grip is >= 0 and < Grips;

    // The hand takes a grip of the held cap. angle: the pointer's direction around the grip's axis, in degrees.
    public bool Press(int cap, int grip, ulong at, double angle)
    {
        LetGo();
        if (!Begins(false, grip) || !double.IsFinite(angle)) return false;
        Cap = cap; Grip = grip; revision = at; last = angle;
        return true;
    }

    // The state moved on under the hand: the drag is over, for its stops were those of the state before.
    public void Move(double angle, ulong at)
    {
        if (!Holds) return;
        if (at != revision) { LetGo(); return; }
        if (!double.IsFinite(angle)) return;
        Turned += Signed(angle - last); last = angle;
    }

    // The stops of this grip's arc, which are what may be drawn on it.
    public IReadOnlyList<CapStop> Stops => Cap is int cap && source.Stops(cap, Grip, revision) is { } stops
        ? stops.Where(stop => double.IsFinite(stop.Degrees) && Math.Abs(Signed(stop.Degrees)) > Reach).ToArray() : Array.Empty<CapStop>();

    // The stop that the hand is on, or none.
    public CapStop? On => Stops.Select(stop => (Stop: stop, Away: Math.Abs(Signed(stop.Degrees - Turned)))).Where(near => near.Away <= Reach)
        .OrderBy(near => near.Away).Select(near => near.Stop).FirstOrDefault();

    // The arrow keys: to the next stop that way, or back to where the cap rests. Without one the cap stays.
    public bool Step(int direction, ulong at)
    {
        if (!Holds || direction == 0) return false;
        if (at != revision) { LetGo(); return false; }
        int way = Math.Sign(direction);
        double[] ahead = Stops.Select(stop => stop.Degrees).Append(0).Select(degrees => Ahead(way * (degrees - Turned))).Where(away => away < 360).ToArray();
        if (ahead.Length == 0) return false;
        double next = Turned + way * ahead.Min();
        if (Math.Abs(next) >= 360) return false;
        Turned = next;
        return true;
    }

    // Tab: the next grip, with the cap back at rest.
    public void NextGrip(int direction)
    {
        if (!Holds || direction == 0) return;
        Grip = (Grip + Math.Sign(direction) + Grips) % Grips; Turned = 0;
    }

    // The hand lets go: on a stop, what to preview; elsewhere, and at another state than the drag's, nothing.
    public CapDrop? Release(ulong at)
    {
        CapDrop? drop = Cap is int cap && at == revision && On is { } stop ? new CapDrop(cap, stop with { Degrees = TurnWay.Degrees(stop.Degrees, Turned) }, revision) : null;
        LetGo();
        return drop;
    }

    // Esc, the loss of the focus, another solve: the drag is over and nothing follows.
    public void LetGo() { Cap = null; Grip = 0; Turned = 0; }

    // The same direction between -180 (not itself) and 180.
    internal static double Signed(double degrees)
    {
        double turned = degrees % 360;
        return turned > 180 ? turned - 360 : turned <= -180 ? turned + 360 : turned;
    }

    // How far ahead it is, over 0 and up to 360; what the hand stands on is a whole turn ahead.
    private static double Ahead(double degrees)
    {
        double turned = degrees % 360;
        if (turned < 0) turned += 360;
        return turned < 1e-6 || turned > 360 - 1e-6 ? 360 : turned;
    }
}
