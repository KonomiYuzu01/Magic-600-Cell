using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 C20 (ADR-D03.6; D03-F-12): what a layout preview's chip opens. A schematic of named boxes shows the layout
// a program prepared, as this frame would show it: each open dock panel, the two main views and each group of panes
// with its tabs. A box whose pane is not shown now is outlined in the preview's colour. Under the schematic one line
// names the panes the layout would close, with a cross, and a customisation's preview adds one line for each layout, key and
// value of the appearance that the same Apply changes (K2 C2). Apply and Dismiss are the sheet's two actions: Enter applies
// and Delete dismisses; Escape closes the sheet and the chip stays. A stale preview says why and cannot be applied.
// Nothing of the frame moves while the sheet is open.
public sealed partial class LayoutPreviewSheet : ChromeOverlay
{
    public const string SheetName = "LayoutPreviewSheet", SchematicName = "LayoutSchematic", ClosesName = "LayoutPreviewCloses", ChangesName = "LayoutPreviewChanges", StaleName = "LayoutPreviewStale";
    public const string ApplyName = "LayoutPreviewApply", DismissName = "LayoutPreviewDismiss";

    public LayoutPreview? Preview { get; private set; }
    // What the preview that is shown next changes beside the arrangement.
    public IReadOnlyList<PreviewChange> Changes { get; set; } = Array.Empty<PreviewChange>();
    public Button ApplyButton { get; private set; } = null!;
    public Button DismissButton { get; private set; } = null!;
    public event Action<LayoutPreview>? Applied;
    public event Action<LayoutPreview>? Dismissed;

    public LayoutPreviewSheet(Func<TokenSet> tokens) : base(tokens, .34f, .12f) { Name = SheetName; }

    // `stale` is why the preview cannot be applied, or null; `title` gives a pane's or panel's shown name.
    public void Show(LayoutPreview preview, IReadOnlyList<LayoutBox> boxes, IReadOnlyList<string> closes, IReadOnlyList<string> opens, string? stale, Func<string, string> title)
    {
        Preview = preview; TokenSet t = Tokens();
        SessionWidgets.Clear(Panel);
        var column = new VBoxContainer();
        column.AddChild(ChromeWidgets.Text("Layout: " + preview.Name, "SheetTitle", true));
        column.AddChild(ChromeWidgets.Text("prepared by " + preview.Id + " · " + preview.Source, "DimLabel", true));
        var schematic = Miniature(boxes, title, Tokens, opens, t.Px("control.height") * 7);
        schematic.Name = SchematicName;
        column.AddChild(schematic);
        var closing = new HBoxContainer { Name = ClosesName }; closing.SetMeta("closes", string.Join("+", closes)); column.AddChild(closing);
        if (closes.Count > 0)
        {
            Label cross = ChromeWidgets.Text("", ""); ChromeIcons.Apply(cross, "pane.close", t.Px("icon.small")); cross.AddThemeColorOverride("font_color", t.C("state.invalid"));
            closing.AddChild(cross);
        }
        closing.AddChild(ChromeWidgets.Text(LayoutPreviews.ClosesLine(closes.Select(title).ToArray()), closes.Count > 0 ? "" : "DimLabel", true));
        if (Changes.Count > 0)
        {
            // The list scrolls past six lines, so Apply stays in reach whatever a script changes.
            var lines = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
            foreach (PreviewChange change in Changes) lines.AddChild(ChromeWidgets.Text(LayoutPreviews.ChangeLine(change), "", true));
            var scroll = new ScrollContainer { Name = ChangesName, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, CustomMinimumSize = new Vector2(0, t.Px("control.height") * Math.Min(Changes.Count, 6)) };
            scroll.AddChild(lines); column.AddChild(scroll);
        }
        if (stale != null)
        {
            Label warn = ChromeWidgets.Text("Stale: " + stale, "", true); warn.Name = StaleName; warn.AddThemeColorOverride("font_color", t.C("severity.warning"));
            column.AddChild(warn);
        }
        column.AddChild(new HSeparator());
        var buttons = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End };
        DismissButton = SessionWidgets.Tool("pane.close", "Dismiss this layout: nothing changes (Delete)", t, () => { if (CanAnswer(buttons)) Dismiss(); }, "Dismiss"); DismissButton.Name = DismissName;
        ApplyButton = SessionWidgets.Tool("task.ok", stale == null ? "Apply this layout (Enter)" : "It cannot be applied: " + stale, t, () => { if (CanAnswer(buttons)) Apply(); }, "Apply"); ApplyButton.Name = ApplyName;
        ApplyButton.Disabled = stale != null;
        buttons.AddChild(DismissButton); buttons.AddChild(ApplyButton);
        Sheet(column, buttons);
        // Enter applies, as the button says, so the focus stands there; a stale layout can only be dismissed.
        Open(); (ApplyButton.Disabled ? DismissButton : ApplyButton).GrabFocus();
    }

    public override bool Key(string key)
    {
        switch (key)
        {
            case "Enter" or "Kp Enter": Apply(); return true;
            case "Delete": Dismiss(); return true;
            default: return false;
        }
    }

    public void Apply() { if (Preview is { } preview && !ApplyButton.Disabled) Safe.Raise(Applied, preview); }
    public void Dismiss() { if (Preview is { } preview) Safe.Raise(Dismissed, preview); }

    // P11.6: shared schematic miniature drawn from LayoutPreviews.Boxes for LayoutPreviewSheet and Settings' rooms/layouts chooser.
    public static Control Miniature(IReadOnlyList<LayoutBox> boxes, Func<string, string> title, Func<TokenSet> tokens, IReadOnlyList<string>? opens = null, float height = 0)
    {
        TokenSet t = tokens();
        float h = height > 0 ? height : t.Px("control.height") * 4;
        var schematic = new Control { CustomMinimumSize = new Vector2(0, h), ClipContents = true, MouseFilter = MouseFilterEnum.Ignore };
        foreach (LayoutBox box in boxes)
        {
            bool isNew = opens != null && box.Kind != LayoutPreviews.ViewKind && box.Panes.Any(opens.Contains);
            var cell = new PanelContainer { MouseFilter = MouseFilterEnum.Ignore, ClipContents = true };
            cell.AnchorLeft = (float)box.X; cell.AnchorTop = (float)box.Y; cell.AnchorRight = (float)(box.X + box.W); cell.AnchorBottom = (float)(box.Y + box.H);
            cell.OffsetLeft = 1; cell.OffsetTop = 1; cell.OffsetRight = -1; cell.OffsetBottom = -1;
            var style = new StyleBoxFlat { BgColor = t.C(box.Kind == LayoutPreviews.ViewKind ? "field.background" : "control.background"), BorderColor = t.C(isNew ? "state.preview" : "panel.border") };
            style.SetBorderWidthAll(isNew ? 2 : 1);
            cell.AddThemeStyleboxOverride("panel", style);
            cell.SetMeta("opens", isNew); cell.SetMeta("kind", box.Kind); cell.SetMeta("panes", string.Join("+", box.Panes));
            string words = box.Kind == LayoutPreviews.ViewKind ? box.Panes[0] : string.Join(" · ", box.Panes.Select(title));
            Label name = ChromeWidgets.Text(words, "MicroLabel", true); name.HorizontalAlignment = HorizontalAlignment.Center;
            cell.AddChild(name); schematic.AddChild(cell);
        }
        return schematic;
    }
}
