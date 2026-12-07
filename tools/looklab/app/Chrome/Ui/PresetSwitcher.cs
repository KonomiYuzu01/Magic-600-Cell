using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.18 (C12): the switcher on a view's border. It shows the present preset's name; a press lists the view's
// presets with the present one checked, and a choice raises that preset's row. A row that cannot run now is listed
// off with its reason. The switcher holds no state of its own and never touches the pick layer.
public sealed partial class PresetSwitcher : Button
{
    public const string NodeName = "PresetSwitcher";

    private readonly ViewPresets presets;
    private readonly string view, viewName;
    public PopupMenu Menu { get; } = new() { Name = "Presets" };
    public event Action<string, string?>? Command;
    // Why a preset's row cannot run now, or null.
    public Func<string, string?, string?>? Unavailable { get; set; }

    public PresetSwitcher(ViewPresets presets, string view, string viewName)
    {
        this.presets = presets; this.view = view; this.viewName = viewName;
        // The switcher takes the keyboard focus: Enter or Space opens the list, and the list takes the arrow keys.
        Name = NodeName; ThemeTypeVariation = "ToolButton";
        AddChild(Menu);
        Pressed += Open;
        Menu.IndexPressed += index => Choose((int)index);
        presets.Changed += Refresh; TreeExiting += () => presets.Changed -= Refresh;
        Refresh();
    }

    public void Refresh()
    {
        ViewPresets.Offer offer = presets.Of(view);
        Text = ViewPresets.Words(offer); TooltipText = ViewPresets.Tip(viewName, offer); Disabled = offer.Entries.Count == 0;
    }

    // The list as it stands now: one item for each preset, the present one checked.
    public void Fill()
    {
        ViewPresets.Offer offer = presets.Of(view);
        Menu.Clear();
        foreach (ViewPresetEntry entry in offer.Entries)
        {
            Menu.AddRadioCheckItem(entry.Name);
            int index = Menu.ItemCount - 1;
            Menu.SetItemChecked(index, entry.Name == offer.Present);
            if (RowGate.Why(Unavailable, entry.Command, entry.Argument) is { } why) { Menu.SetItemDisabled(index, true); Menu.SetItemTooltip(index, RowGate.Prefix + why); }
        }
    }

    public void Open()
    {
        Fill();
        Vector2 at = GetScreenPosition() + new Vector2(0, Size.Y);
        Menu.Position = new Vector2I((int)at.X, (int)at.Y);
        Menu.Popup();
    }

    // Raises the row of the preset at this place in the list, unless it is off. Answers whether it was raised.
    public bool Choose(int index)
    {
        ViewPresets.Offer offer = presets.Of(view);
        if (index < 0 || index >= offer.Entries.Count) return false;
        ViewPresetEntry entry = offer.Entries[index];
        if (RowGate.Why(Unavailable, entry.Command, entry.Argument) != null) return false;
        Safe.Raise(Command, entry.Command, entry.Argument);
        return true;
    }

    // Puts a switcher on each view that offers a preset, once, at the head of the view's tools; the host calls it again
    // after the frame is rebuilt.
    public static void Dress(ChromeFrame frame, ViewPresets presets, Action<string, string?> run, Func<string, string?, string?>? unavailable)
    {
        foreach ((ViewFrame view, string id) in new[] { (frame.Global, ViewPresets.Global), (frame.Local, ViewPresets.Local) })
        {
            if (view == null || !IsInstanceValid(view) || view.Tools.GetNodeOrNull(NodeName) != null || presets.Of(id).Entries.Count == 0) continue;
            var switcher = new PresetSwitcher(presets, id, view.ViewName) { Unavailable = unavailable };
            switcher.Command += run;
            view.Tools.AddChild(switcher); view.Tools.MoveChild(switcher, 0);
        }
    }

    public static PresetSwitcher? Of(ViewFrame view) => view.Tools.GetNodeOrNull<PresetSwitcher>(NodeName);
}
