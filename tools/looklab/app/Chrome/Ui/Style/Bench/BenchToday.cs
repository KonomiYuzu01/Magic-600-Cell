using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The controls of today's window, as the theme draws them, for a style that has no form of its own for a part (row S3). A control shows the
// state that it is told: the theme's box for that state lies on it, without a pointer or a key. Where the theme has nothing for a state, the
// control looks as at rest, which is what the window does today. A part with a drawing of its own, such as the rail, shows its ground and its words.
public static class BenchToday
{
    public static Control Of(BenchPart part, TokenSet tokens)
    {
        string say = part.Name.Split(',')[0]; say = say.Length > 22 ? say[..22] : say;
        switch (part.Id)
        {
            case "el.button" or "el.button.main" or "bar.solve" or "bar.changes" or "commit" or "repairs.stage" or "stops": return new Button { Text = "Preview", ClipText = true, ThemeTypeVariation = part.Id == "el.button.main" ? ControlSlots.MainButton : "" };
            case "el.button.sign" or "view.reset" or "icon.command": { var key = ChromeWidgets.Tool("", ""); ChromeIcons.Apply(key, "panel.tune", tokens.Px("icon.small")); return key; }
            case "tools.key" or "el.switch": { Button key = ChromeWidgets.Tool("Tune", "", true); key.ClipText = true; return key; }
            case "bar.rooms" or "notebook.tabs": { Button tab = ChromeWidgets.Tool("Solve", "", true, "TabButton"); tab.ClipText = true; return tab; }
            case "el.radial": return new Button { Text = "Preview", ClipText = true, ThemeTypeVariation = "RadialButton" };
            case "el.choice": { var choice = new OptionButton(); choice.AddItem("Preview"); choice.ClipText = true; choice.FitToLongestItem = false; return choice; }
            case "el.slider" or "view.depth": return new HSlider { Value = 40 };
            case "el.scroll": return new VScrollBar { MaxValue = 100, Page = 30, Value = 20 };
            case "el.field" or "el.number" or "bar.finder" or "notebook.find" or "capmap.prompt": return new PlainField { Text = part.Id == "el.number" ? "1204" : say };
            case "el.text" or "source" or "console" or "notebook": return new TextEdit { Text = "let a = turn(3)\n" + say };
            case "el.list" or "box" or "locks" or "repairs": { var list = new ItemList(); foreach (int i in Enumerable.Range(1, 4)) list.AddItem($"{say} {i}"); return list; }
            case "el.table": { var table = new Tree { Columns = 2, HideRoot = true }; TreeItem root = table.CreateItem(); foreach (int i in Enumerable.Range(1, 4)) { TreeItem row = table.CreateItem(root); row.SetText(0, $"Row {i}"); row.SetText(1, (i * 37).ToString()); } return table; }
            case "el.progress": return new ProgressBar { Value = 40, ShowPercentage = false };
            case "el.line": return new HSeparator();
            case "window.seam": return new VSeparator();
            case "el.empty": return ChromeWidgets.Empty("state.empty", "Nothing here yet");
            case "keys.key": return ChromeWidgets.KeyCap("Q");
        }
        string ground = part.Id switch
        {
            "bar" => "BarTop", "keys" => "BarBottom", "band" or "el.notice" or "el.chip" or "window.mark" => "Chip", "el.row" or "console.line" => "Row", "global" or "local" or "further" or "view.corner" => "ViewFrame",
            "rail" or "rail.cell" or "rail.nu" or "gauges" => "RailGround", "timeline" or "steps.facts" => "StripGround", "el.sheet" or "el.question" or "el.finder" or "el.shortcuts" or "window.drawer" => "OverlayBox", "keymap" => "KeyMapBody", "bar.clock" => "ReadoutCell",
            "window" or "stage" => "FrameGround", _ => "PanelContainer",
        };
        var box = new PanelContainer { ThemeTypeVariation = ground }; if (part.Id is "el.menu" or "el.tip") box.SetMeta("bench", part.Id == "el.menu" ? "PopupMenu" : "TooltipPanel");
        var words = new VBoxContainer(); box.AddChild(words);
        foreach (TextRole role in part.Words) words.AddChild(ChromeWidgets.Text(BenchCell.Say(role, say), role switch { TextRole.Title => "TitleLabel", TextRole.Heading => "HeadingLabel", TextRole.Hint => "MicroLabel", TextRole.Label => "DimLabel", TextRole.Code => "CodeLabel", TextRole.Body => "ContentLabel", _ => "" }, true));
        return box;
    }

    // The control as it looks in these states. It is asked when they change.
    public static void Dress(Control control, PartStates states)
    {
        bool has(PartStates one) => (states & one) != 0; string type = control.ThemeTypeVariation.ToString() is { Length: > 0 } own ? own : control.GetClass();
        foreach (string name in new[] { "normal", "panel" }) control.RemoveThemeStyleboxOverride(name);
        foreach (string name in new[] { "font_color", "font_uneditable_color" }) control.RemoveThemeColorOverride(name);
        foreach (Node child in control.GetChildren(true)) if (child.Name == "BenchFocus") { control.RemoveChild(child); child.Free(); }
        void Put(string at, string from, string of) { if (control.HasThemeStylebox(from, of)) control.AddThemeStyleboxOverride(at, control.GetThemeStylebox(from, of)); }
        switch (control)
        {
            case Button button:
                button.Disabled = has(PartStates.Disabled); string look = has(PartStates.Pressed | PartStates.Chosen) ? "pressed" : has(PartStates.Hover) ? "hover" : "";
                if (look.Length > 0) { Put("normal", look, type); string ink = $"font_{look}_color"; if (button.HasThemeColor(ink, type)) button.AddThemeColorOverride("font_color", button.GetThemeColor(ink, type)); }
                if (has(PartStates.Focus)) { var ring = new Panel { Name = "BenchFocus", MouseFilter = Control.MouseFilterEnum.Ignore }; ring.AddThemeStyleboxOverride("panel", button.GetThemeStylebox("focus", type)); button.AddChild(ring, false, Node.InternalMode.Back); ring.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect); }
                break;
            case LineEdit line: line.Editable = !has(PartStates.Disabled); if (has(PartStates.Focus)) Put("normal", "focus", "LineEdit"); break;
            case TextEdit text: text.Editable = !has(PartStates.Disabled); if (has(PartStates.Focus)) Put("normal", "focus", "TextEdit"); break;
            case ItemList list: list.DeselectAll(); if (has(PartStates.Chosen | PartStates.Pressed)) list.Select(0); break;
            case Slider slider: slider.Editable = !has(PartStates.Disabled); break;
            case PanelContainer box:
                if (box.HasMeta("bench")) Put("panel", "panel", box.GetMeta("bench").AsString());
                else if (type == "Row" && has(PartStates.Chosen)) Put("panel", "panel", "RowSelected");
                else if (type == "ViewFrame" && has(PartStates.Focus)) Put("panel", "panel", "ViewFrameFocus");
                break;
        }
    }
}
