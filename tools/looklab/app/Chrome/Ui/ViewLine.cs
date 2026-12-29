using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A part of a view's readouts that takes one line or none while the view is low (ViewFrame.Fold).
public interface IFolds { void Fold(bool on); }

// A sentence with a shorter one for a low view. The whole sentence is then its tooltip.
internal sealed partial class FoldLine : HBoxContainer, IFolds
{
    private readonly Label line;
    private string words = "", tip = "";
    private string? brief;
    private bool folded;
    public FoldLine(Label line) { this.line = line; }
    public void Say(string words, string? brief, string? tip) { (this.words, this.brief, this.tip) = (words, brief, tip ?? ""); Write(); }
    public void Fold(bool on) { folded = on; Write(); }
    private void Write() => (line.Text, line.TooltipText) = folded && brief != null ? (brief, tip.Length > 0 ? words + "\n" + tip : words) : (words, tip);
}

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
        string? action = null, string? actionTip = null, System.Action? onAction = null, string? brief = null)
    {
        if (!GodotObject.IsInstanceValid(view)) return;
        FoldLine? row = view.Readouts.GetNodeOrNull<FoldLine>(name);
        if (words == null)
        {
            if (row != null) { view.Readouts.RemoveChild(row); row.QueueFree(); }
            return;
        }
        Label line;
        Button button;
        if (row == null)
        {
            line = ChromeWidgets.Text("", "MicroLabel"); line.Name = "Text";
            row = new FoldLine(line) { Name = name, SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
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
        row.Say(words, brief, tip);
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
