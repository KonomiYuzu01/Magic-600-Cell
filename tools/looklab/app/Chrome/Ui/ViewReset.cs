using System;
using Godot;

namespace Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q12.2; B-01, B-21): each view has a button that puts its opening picture back, among its
// tools. It is the row view.reset with the view named, which the key gives to the view it is over.
public static class ViewReset
{
    public const string NodeName = "ViewReset";

    // Once on each view; the host calls it again after the frame is rebuilt.
    public static void Dress(ChromeFrame frame, Action<string, string?> run)
    {
        foreach ((ViewFrame view, string id) in new[] { (frame.Global, ViewPresets.Global), (frame.Local, ViewPresets.Local) })
        {
            if (view == null || !GodotObject.IsInstanceValid(view) || view.Tools.GetNodeOrNull(NodeName) != null) continue;
            string key = frame.Keys?.KeysFor(CameraRows.ResetRow, null) ?? "";
            Button reset = ChromeWidgets.Tool("Reset", $"Put {view.ViewName}'s opening picture back{(key.Length > 0 ? $" ({key})" : "")}");
            reset.Name = NodeName; reset.FocusMode = Control.FocusModeEnum.All;
            reset.Pressed += () => run(CameraRows.ResetRow, id);
            view.Tools.AddChild(reset);
        }
    }
}
