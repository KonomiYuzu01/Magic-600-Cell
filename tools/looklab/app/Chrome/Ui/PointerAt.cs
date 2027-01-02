using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// Which control has a point: the engine's own question of a press (the last one drawn that takes the pointer there), asked of any point and
// at any time. The engine answers it for the last place of the pointer alone, and only after the window has seen the event.
public static class PointerAt
{
    // Whether a class says itself which points are its own. The engine's answer for the others is their box.
    private static readonly ConcurrentDictionary<Type, bool> own = new();
    private static bool Own(Type type) => own.GetOrAdd(type, one => one.GetMethod(nameof(Control._HasPoint), new[] { typeof(Vector2) })?.DeclaringType is { } by && by.Assembly != typeof(Control).Assembly);

    public static bool Has(Control control, Vector2 inside) => Own(control.GetType()) ? control._HasPoint(inside) : new Rect2(Vector2.Zero, control.Size).HasPoint(inside);

    /// <summary>The control under `root` that has this point of the canvas, `root` itself included, or null.</summary>
    public static Control? Under(CanvasItem root, Vector2 canvas)
    {
        if (!root.IsVisibleInTree()) return null;
        // What stands at the top level lies over everything else, wherever its parent is and whatever that cuts off.
        var tops = new List<CanvasItem>();
        Transform2D all = root.GetGlobalTransform(); bool flat = Flat(all);
        Control? found = In(root, flat ? canvas : (all * root.GetTransform().AffineInverse()).AffineInverse() * canvas, tops, flat);
        for (int i = 0; i < tops.Count; i++) if (In(tops[i], canvas, tops, false) is { } over) return over;
        return found;
    }

    // What a style grows from nothing has no extent yet: it has no point, nor has what is in it, and its transform has no inverse.
    private static bool Flat(Transform2D stands) => stands.Determinant() == 0;

    /// <summary>A point of the canvas in the control's own pixels, or null while the control has no extent.</summary>
    public static Vector2? Inside(Control control, Vector2 canvas) => control.GetGlobalTransform() is var stands && Flat(stands) ? null : stands.AffineInverse() * canvas;

    // at: in the space that `item` stands in. passed: only what stands at the top level is still looked for.
    private static Control? In(CanvasItem item, Vector2 at, List<CanvasItem> tops, bool passed)
    {
        Transform2D stands = item.GetTransform(); passed |= Flat(stands);
        var control = item as Control; Vector2 inside = passed ? at : stands.AffineInverse() * at;
        bool has = !passed && control != null && Has(control, inside); Control? found = null;
        bool cut = passed || control is { ClipContents: true } && !has;
        for (int i = item.GetChildCount(true) - 1; i >= 0; i--)
        {
            if (item.GetChild(i, true) is not CanvasItem { Visible: true } child) continue;
            if (child.TopLevel) tops.Add(child);
            else if (In(child, inside, tops, cut || found != null) is { } one) found ??= one;
        }
        return found ?? (has && control!.GetMouseFilterWithOverride() != Control.MouseFilterEnum.Ignore ? control : null);
    }
}
