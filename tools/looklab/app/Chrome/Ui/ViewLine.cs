using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A readout line of its own on a view's frame, below the status (ported from the Jumble host's default-cap line, which
// now uses it): dim, wrapped, its tooltip the hint. No words remove the line, unless the caller keeps it: SF5 (27 Nov
// 2026), a kept line stays blank at the height it had, so a view's opening keeps its size while what the line reads
// is still asked for (a named cap at a state no sample holds, as after a twist).
public static class ViewLine
{
    public static void Set(ViewFrame view, string name, string? words, string? tip, Color colour, bool keep = false)
    {
        if (!GodotObject.IsInstanceValid(view)) return;
        Label? line = view.Readouts.GetNodeOrNull<Label>(name);
        if (words == null)
        {
            if (line == null) return;
            if (!JumbleTint.BorderRowKept(keep, true, "")) { view.Readouts.RemoveChild(line); line.QueueFree(); return; }
            line.CustomMinimumSize = new Vector2(0, System.Math.Max(line.CustomMinimumSize.Y, line.Size.Y));
            line.Text = ""; line.TooltipText = "";
            return;
        }
        if (line == null)
        {
            line = ChromeWidgets.Text("", "MicroLabel"); line.Name = name;
            line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.MouseFilter = Control.MouseFilterEnum.Pass;
            line.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill; view.Readouts.AddChild(line);
        }
        line.CustomMinimumSize = Vector2.Zero;
        line.Text = words; line.TooltipText = tip ?? "";
        line.AddThemeColorOverride("font_color", colour);
    }

    // A readout line with an optional small keyboard-focusable action button on the same row.
    public static void SetAction(ViewFrame view, string name, string? words, string? tip, Color colour,
        string? action = null, string? actionTip = null, System.Action? onAction = null)
    {
        if (!GodotObject.IsInstanceValid(view)) return;
        HBoxContainer? row = view.Readouts.GetNodeOrNull<HBoxContainer>(name);
        if (words == null)
        {
            if (row != null) { view.Readouts.RemoveChild(row); row.QueueFree(); }
            return;
        }
        Label line;
        Button button;
        if (row == null)
        {
            row = new HBoxContainer { Name = name, SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
            line = ChromeWidgets.Text("", "MicroLabel"); line.Name = "Text";
            line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.MouseFilter = Control.MouseFilterEnum.Pass;
            line.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill;
            button = new Button { Name = "ApplyButton", ThemeTypeVariation = "ToolButton", Visible = false };
            row.AddChild(line); row.AddChild(button);
            view.Readouts.AddChild(row);
        }
        else
        {
            line = row.GetNode<Label>("Text");
            button = row.GetNode<Button>("ApplyButton");
        }
        line.Text = words; line.TooltipText = tip ?? "";
        line.AddThemeColorOverride("font_color", colour);
        bool show = action != null && onAction != null;
        if (button.Visible != show) button.Visible = show;
        if (show)
        {
            button.Text = action!; button.TooltipText = actionTip ?? "";
            button.SetMeta("on_action", Callable.From(onAction!));
            if (!button.HasMeta("wired"))
            {
                button.SetMeta("wired", true);
                button.Pressed += () => { if (button.GetMeta("on_action").AsCallable() is { } call) call.Call(); };
            }
        }
    }

    // K2 P7: a line that names keys (HintWords): its words, and each key as a key cap, wrapping as the readouts do. Its tooltip is
    // `tip`, which says the same and more, or the words.
    public static void SetHint(ViewFrame view, string name, string? words, Color colour, string? tip = null)
    {
        if (!GodotObject.IsInstanceValid(view)) return;
        HFlowContainer? line = view.Readouts.GetNodeOrNull<HFlowContainer>(name);
        string plain = tip ?? HintWords.Plain(words ?? "");
        if (line != null && words != null && line.TooltipText == plain)
        {
            // The same words after a change of the theme take its colour; a key cap has the theme's own.
            foreach (Label part in line.GetChildren().OfType<Label>()) part.AddThemeColorOverride("font_color", colour);
            return;
        }
        if (line != null) { view.Readouts.RemoveChild(line); line.QueueFree(); }
        if (words == null) return;
        line = new HFlowContainer { Name = name, TooltipText = plain, MouseFilter = Control.MouseFilterEnum.Pass, SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
        foreach (var (text, key) in HintWords.Parts(words))
        {
            if (key) { line.AddChild(ChromeWidgets.KeyCap(text)); continue; }
            Label part = ChromeWidgets.Text(text, "MicroLabel");
            part.AddThemeColorOverride("font_color", colour);
            line.AddChild(part);
        }
        view.Readouts.AddChild(line);
    }
}
