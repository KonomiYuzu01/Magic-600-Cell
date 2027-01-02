using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using Godot;

namespace Magic600.Chrome;

// The pictures of a control, by number, for the forms that draw on it. One form draws on every control that shows its part, and each of these has a
// state and a size of its own, so the holds belong to the control and not to the form:   BakedOn.Of(on, 0).Draw(wish);
// They go with the control. After a change of the style, the theme or the text size those go too that the new form did not ask for: a control that is
// seen is drawn at the change, and one that is not wishes its pictures again when it is shown.
public static class BakedOn
{
    private sealed class Set { public readonly List<Baked> Holds = new(); public readonly List<ulong> Asked = new(); public ulong Redrawn; }
    private static readonly ConditionalWeakTable<CanvasItem, Set> sets = new();
    private static ulong turn; private static bool waits;
    static BakedOn() => PartStyles.Changed += Changed;

    public static Baked Of(CanvasItem on, int number)
    {
        Set set = sets.GetOrCreateValue(on); while (set.Holds.Count <= number) { set.Holds.Add(new Baked(on)); set.Asked.Add(0); }
        set.Asked[number] = turn; return set.Holds[number];
    }

    private static void Changed()
    {
        turn++; Later();
    }

    private static void Later()
    {
        if (waits || Engine.GetMainLoop() is not SceneTree tree) return;
        waits = true; tree.CreateTimer(.1, true, false, true).Timeout += Sweep;
    }

    private static void Sweep()
    {
        waits = false; bool again = false; ulong now = turn;
        foreach (var (on, set) in sets)
        {
            bool stale = false; for (int i = 0; i < set.Holds.Count; i++) if (set.Asked[i] < now) { stale = true; break; }
            if (!stale) continue;
            if (GodotObject.IsInstanceValid(on) && on.IsVisibleInTree() && set.Redrawn < now)
            {
                set.Redrawn = now; on.QueueRedraw(); again = true; continue;
            }
            for (int i = 0; i < set.Holds.Count; i++) if (set.Asked[i] < now) set.Holds[i].Ask(null);
        }
        if (again) Later();
    }
}
