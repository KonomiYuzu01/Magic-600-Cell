using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// K0: the step `over_views` of a script. What stands over the picture of a view has its own presses, and the puzzle has none of them. The
/// controls are found by resting the pointer all over both openings and asking the engine what is under it, so one that a part or a style puts
/// there later is tried as well. Each gets a press, a drag, a press with Ctrl, the right button and the wheel through the window's own input, and
/// the camera, the pan, the zoom and the picks must stand as they stood. The button is let go outside the control, so that none of them runs.
/// </summary>
internal static class ShellOverViews
{
    private const float Net = 20;

    private static (int, int, int, int, int) State => (ShellPick.Clicks, ShellPick.Count, ShellJumble.Camera.Turns, ShellJumble.Pan.Steps, ShellJumble.Zoom.Notches);

    private static void Send(InputEvent input)
    {
        Input.ParseInputEvent(input);
        Input.FlushBufferedEvents();
    }

    private static void Move(Vector2 at, MouseButtonMask held = 0) => Send(new InputEventMouseMotion { Position = at, GlobalPosition = at, ButtonMask = held });

    private static void Button(Vector2 at, MouseButton button, bool down, bool ctrl = false) => Send(new InputEventMouseButton
    {
        ButtonIndex = button, Pressed = down, CtrlPressed = ctrl, Position = at, GlobalPosition = at, Factor = 1,
        ButtonMask = down && button is MouseButton.Left or MouseButton.Right ? (MouseButtonMask)(1 << ((int)button - 1)) : 0,
    });

    private static void Press(Vector2 at, MouseButton button, Vector2 end, bool ctrl = false)
    {
        Button(at, button, true, ctrl);
        var held = button == MouseButton.Left ? MouseButtonMask.Left : MouseButtonMask.Right;
        for (var i = 1; end != at && i <= 4; i++) Move(at.Lerp(end, i / 4f), held);
        Button(end, button, false, ctrl);
    }

    /// <summary>What the step found: how many controls, their names, and what each let through to the puzzle.</summary>
    public static string Play(ChromeFrame frame)
    {
        var port = frame.GetViewport();
        var met = new Dictionary<Control, Vector2>();
        Vector2? free = null;
        foreach (var (opening, view) in new[] { (frame.Opening, frame.Global), (frame.LocalOpening, frame.Local) })
        {
            if (!opening.HasArea()) continue;
            for (var y = opening.Position.Y + 2; y < opening.End.Y; y += Net)
                for (var x = opening.Position.X + 2; x < opening.End.X; x += Net)
                {
                    var at = new Vector2(x, y).Floor();
                    Move(at);
                    // The picture is the place that the view stands in, or what it shows; any other control lies over it.
                    if (port.GuiGetHoveredControl() is not { } on || on == view.Slot || on.IsAncestorOf(view.Slot) || view.Content is { } shown && (on == shown || shown.IsAncestorOf(on) && on.GetGlobalRect().Grow(1).Encloses(opening)))
                    {
                        if (view == frame.Global && !frame.OnGround(at)) free ??= at;
                    }
                    else met.TryAdd(on, at);
                }
        }
        var wrong = new List<string>();
        foreach (var (control, at) in met)
        {
            var name = control.GetType().Name + " " + control.Name;
            foreach (var (act, run) in new (string, Action)[]
            {
                ("press", () => Press(at, MouseButton.Left, new Vector2(-9, -9))),
                ("drag", () => { Button(at, MouseButton.Left, true); Move(at + new Vector2(6, 4), MouseButtonMask.Left); Move(at + new Vector2(12, 8), MouseButtonMask.Left); Move(new Vector2(-9, -9), MouseButtonMask.Left); Button(new Vector2(-9, -9), MouseButton.Left, false); }),
                ("ctrl press", () => Press(at, MouseButton.Left, new Vector2(-9, -9), true)),
                ("right drag", () => Press(at, MouseButton.Right, new Vector2(-9, -9))),
                ("wheel", () => { Button(at, MouseButton.WheelUp, true); Button(at, MouseButton.WheelUp, false); }),
            })
            {
                if (!GodotObject.IsInstanceValid(control)) break;
                var was = State;
                run();
                if (State != was) wrong.Add(name + ": " + act);
            }
        }
        // The same acts on the picture itself do reach the puzzle, or the run has proved nothing.
        if (free is { } open)
        {
            var was = State;
            Press(open, MouseButton.Left, open + new Vector2(24, 0));
            Press(open, MouseButton.Left, open - new Vector2(24, 0));
            if (State == was) wrong.Add("the picture: no drag turns it");
        }
        Move(new Vector2(-9, -9));
        var names = string.Join(", ", met.Keys.Where(GodotObject.IsInstanceValid).Select(control => control.Name.ToString()).Where(name => !name.StartsWith('@')).Distinct().Order(StringComparer.Ordinal));
        return $"over views {met.Count} ({names}) wrong {wrong.Count}" + (wrong.Count > 0 ? ": " + string.Join("; ", wrong) : "") + (free == null ? " no free picture" : "");
    }
}
