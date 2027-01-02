using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The keyboard from seat to seat (SeatSteps), in the arrangement and in a style's floor plans. A part that can have it answers GrabFocus on
// its body; in one that does not, what had it there last has it again, else its first field or button.
public sealed partial class ChromeFrame
{
    private readonly Dictionary<string, Control> lastIn = new(StringComparer.Ordinal);

    private bool SeatKey(string key)
    {
        if (!SeatSteps.Words.ContainsKey(key)) return false;
        StepSeat(key == SeatSteps.On ? 1 : -1); return true;
    }

    private bool HasSecond => surfaces?.Window != null;
    /// <summary>F8 and Shift+F8 (SecondSteps). The second window gives its own keys here with `there`, those that no row of the solver's has.</summary>
    public bool SecondKey(string key, bool there = false)
    {
        if (!HasSecond || !SecondSteps.Words.ContainsKey(key)) return false;
        string? second = surfaces!.Second;
        if (key == SecondSteps.Other)
        {
            if (second == null) Say(SecondSteps.Nothing, true); else if (there) GetWindow().GrabFocus(); else surfaces.Front(second);
            return true;
        }
        Flush(); Control? owner = there ? null : GetViewport().GuiGetFocusOwner();
        string? at = owner == null ? null : Standing().FirstOrDefault(one => one.Body() is { } body && IsInstanceValid(body) && (body == owner || body.IsAncestorOf(owner))).Id;
        if (SecondSteps.Row(second, at == null ? null : Parts.UnitOf(at)?.Id) is { } row) RunRow(row.Row, row.Surface); else Say(SecondSteps.Choose, true);
        return true;
    }

    // What the keyboard can go to now: each part on the screen that has something for it.
    private List<(string Id, Control Body, Control Target)> SeatStops()
    {
        var stops = new List<(string Id, Control Body, Control Target)>();
        foreach (var one in Standing())
        {
            if (one.Id is Parts.Global or Parts.Local || one.Body() is not { } body || !IsInstanceValid(body) || !body.IsVisibleInTree() || !IsAncestorOf(body)) continue;
            Control? target = Takes(body) ? body : lastIn.GetValueOrDefault(one.Id) is { } last && IsInstanceValid(last) && body.IsAncestorOf(last) && Takes(last) ? last : First(body);
            if (target != null) stops.Add((one.Id, body, target));
        }
        // What stands round a view is a stop of its own, beside the view that it stands round.
        foreach (string view in round.Keys)
            if (RoundOf(view) is { Round: var ring } && ring.IsVisibleInTree() && IsAncestorOf(ring) && (Takes(ring) ? ring : lastIn.GetValueOrDefault("round." + view) is { } was && IsInstanceValid(was) && ring.IsAncestorOf(was) && Takes(was) ? was : First(ring)) is { } takes) stops.Add(("round." + view, ring, takes));
        return stops;
    }
    private static bool Takes(Control one) => one.FocusMode == FocusModeEnum.All && one.IsVisibleInTree() && one is not BaseButton { Disabled: true };
    private static Control? First(Node of)
    {
        foreach (Node child in of.GetChildren())
        {
            if (child is Control one && Takes(one)) return one;
            if (child is not Godot.Window && First(child) is { } inner) return inner;
        }
        return null;
    }

    public void StepSeat(int by)
    {
        if (!IsInsideTree() || OpenOverlay != null) return;
        Flush();
        var stops = SeatStops(); Control? owner = GetViewport().GuiGetFocusOwner(); string? now = Choice.Chosen != null && !Choice.Kept ? SeatSteps.Views : null;
        if (owner != null && stops.FirstOrDefault(stop => stop.Body == owner || stop.Body.IsAncestorOf(owner)) is { Id: not null } at) { now = at.Id; lastIn[at.Id] = owner; }
        PaneRect Box(Control of) { Rect2 box = of.GetGlobalRect(); return new PaneRect((int)box.Position.X, (int)box.Position.Y, (int)box.Size.X, (int)box.Size.Y); }
        // The sheet after a finished orbit lies over the seats, and is the first one from wherever the keyboard is (P4.16).
        string? to = by > 0 && now != Parts.Handover && Lies(Parts.Handover) && stops.Any(stop => stop.Id == Parts.Handover) ? Parts.Handover : SeatSteps.To(stops.Select(stop => (stop.Id, Box(stop.Body))).Append((SeatSteps.Views, Box(Global))).ToArray(), now, by);
        if (to == null || to == now) return;
        if (to == SeatSteps.Views) { owner?.ReleaseFocus(); Choose(Choice.Last == ViewChoice.Local && LocalHide.Hidden ? ViewChoice.Global : Choice.Last); return; }
        Control target = stops.First(stop => stop.Id == to).Target;
        Choice.End(); target.GrabFocus(); InSight.Bring(target, target);
    }
}
