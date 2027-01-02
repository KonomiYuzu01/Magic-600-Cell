using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.3 (T1-Q1 (a); D03-F-03, F-04): the layer a pane or tab drag draws. A press on a free pane's tab, or on
// the empty part of its head, that moves past the threshold starts a drag of that pane. While it lasts the layer
// draws the drop zones of the pane under the pointer and fills the one a release would take, and a hint says
// where the pane would go. A zone the frame's model would refuse draws crossed, in the invalid colour, and the
// hint says "Not here" with the model's reason, before the release. The release makes the drop through the
// model, so a refused one changes nothing and the frame says its reason as it always did; Escape lets the drag
// go. The locked pair has no tab and no drag: it moves by "Move pane" and by a layout value (PaneMoves).
//
// ADR-D03 D12 (ADR-D03.42; ADR-D01.83): a host's own drag over the same zones, for a tab that is no pane of the
// frame yet (a log's tab of the document row, dragged into a split to compare two logs). The host names what is
// dragged, says why a zone of a pane would refuse it, and makes the drop itself; the layer draws it as any drag.
public sealed record PaneDragRules(string Title, Func<string, DropZone, string?> Reason, Func<string, DropZone, bool> Drop);

public sealed partial class PaneDragLayer : Control
{
    public const string LayerName = "PaneDrag", PlateName = "PaneDropPlate", HintName = "PaneDropHint";
    // How far the pointer moves with the button down before a press is a drag.
    public const float Threshold = 8;
    private readonly ChromeFrame frame;
    private readonly PanelContainer plate = new() { Name = PlateName, ThemeTypeVariation = "Chip", Visible = false, MouseFilter = MouseFilterEnum.Ignore };
    private readonly Label hint = new() { Name = HintName, ThemeTypeVariation = "MicroLabel", MouseFilter = MouseFilterEnum.Ignore };
    private Rect2 area;

    // The pane being dragged, the pane under the pointer, the zone a release would take and why the model would
    // refuse it; each is null where there is none.
    public string? Pane { get; private set; }
    public string? Target { get; private set; }
    public DropZone? Zone { get; private set; }
    public string? Reason { get; private set; }
    // The host's rules for the drag that is on (D12), or null for a drag of a pane of the frame.
    private PaneDragRules? own;
    public string Hint => hint.Text;
    public bool HintShown => plate.Visible;
    // Where a target lies in the window. A check that runs before the frame is laid out gives its own.
    public Func<Control, Rect2> RectOf { get; set; } = over => over.GetGlobalRect();

    public PaneDragLayer(ChromeFrame frame)
    {
        this.frame = frame; Name = LayerName; MouseFilter = MouseFilterEnum.Ignore; Visible = false;
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        plate.AddChild(hint); AddChild(plate);
    }

    // A press on this control that moves past the threshold starts a drag of the pane. A host's own drag gives its
    // rules when the drag starts, or none where that tab does not drag.
    public void Follow(Control handle, string pane, Func<PaneDragRules?>? rules = null)
    {
        Vector2? pressed = null;
        handle.GuiInput += e =>
        {
            if (e is InputEventMouseButton { ButtonIndex: MouseButton.Left } button) pressed = button.Pressed ? button.GlobalPosition : null;
            else if (e is InputEventMouseMotion motion && pressed is { } from && Pane == null && from.DistanceTo(motion.GlobalPosition) >= Threshold)
            {
                pressed = null;
                PaneDragRules? with = rules?.Invoke();
                if (rules != null && with == null) return;
                Begin(pane, with); Move(motion.GlobalPosition);
            }
        };
    }

    public void Begin(string pane, PaneDragRules? rules = null)
    {
        own = rules; Pane = pane; Target = null; Zone = null; Reason = null; Visible = true; plate.Visible = false; QueueRedraw();
    }

    // The pointer is here, in the window's coordinates.
    public void Move(Vector2 at)
    {
        if (Pane is not { } pane) return;
        Target = null; Zone = null; Reason = null;
        foreach ((Control over, string target) in frame.PaneTargets(pane))
        {
            Rect2 rect = RectOf(over);
            if (PaneDrops.ZoneAt(rect.Size.X, rect.Size.Y, at.X - rect.Position.X, at.Y - rect.Position.Y) is not { } zone) continue;
            Target = target; Zone = zone; Reason = own != null ? own.Reason(target, zone) : frame.Model.DropReason(pane, target, zone);
            area = new Rect2(rect.Position - GlobalPosition, rect.Size);
            break;
        }
        plate.Visible = Zone != null;
        if (Zone is { } shown)
        {
            hint.Text = PaneDrops.Hint(own?.Title ?? frame.PaneTitle(pane), shown, frame.PaneTitle(Target!), Reason);
            hint.AddThemeColorOverride("font_color", frame.Tokens.C(Reason != null ? "state.invalid" : "text.dim"));
            plate.ResetSize();
            Rect2 lies = ZoneRect(shown);
            plate.Position = (lies.GetCenter() - plate.Size / 2).Clamp(Vector2.Zero, (Size - plate.Size).Max(Vector2.Zero));
        }
        QueueRedraw();
    }

    // The release, or a cancel. The drop is the model's: one it refuses changes nothing, and the frame says why.
    public bool End(bool drop)
    {
        frame.DragBegins();
        bool dropped = Release(drop);
        frame.DragEnds();
        return dropped;
    }

    private bool Release(bool drop)
    {
        string? pane = Pane, target = Target; DropZone? zone = Zone; PaneDragRules? with = own;
        own = null; Pane = null; Target = null; Zone = null; Reason = null; Visible = false; plate.Visible = false;
        // C21: the drop is the pointer's own step. This layer hears the release before the frame does.
        if (drop) frame.PointerActs();
        return drop && pane != null && target != null && zone is { } to && (with != null ? with.Drop(target, to) : frame.Model.Drop(pane, target, to));
    }

    private Rect2 ZoneRect(DropZone zone)
    {
        (double x, double y, double width, double height) = PaneDrops.Rect(zone, area.Size.X, area.Size.Y);
        return new Rect2(area.Position + new Vector2((float)x, (float)y), new Vector2((float)width, (float)height));
    }

    public override void _Draw()
    {
        if (Pane == null || Zone is not { } zone) return;
        bool refused = Reason != null;
        Color ink = frame.Tokens.C(refused ? "state.invalid" : "accent.strong");
        // A style may mark the landing place by itself: then only that one is shown.
        if (PartStyles.Stands && PartStyles.Now.Form("window.layout") is IDrawnForm form)
        {
            Rect2 place = ZoneRect(zone); DrawSetTransform(place.Position); form.Draw(this, new PartLook(new PartSize((int)place.Size.X, (int)place.Size.Y), refused ? PartStates.Wrong : PartStates.Rest, Array.Empty<double>(), 0)); DrawSetTransform(Vector2.Zero); return;
        }
        // The edge zones of the pane under the pointer, faint, and the zone a release would take, filled.
        foreach (DropZone each in PaneDrops.Zones)
            if (each != DropZone.Tab && each != zone) DrawRect(ZoneRect(each), ink with { A = .3f }, false, 1);
        Rect2 shown = ZoneRect(zone);
        DrawRect(shown, ink with { A = refused ? .14f : .2f }); DrawRect(shown, ink, false, 2);
        // A refused zone is crossed, so it is not told by its colour alone.
        if (refused)
        {
            DrawLine(shown.Position, shown.End, ink with { A = .7f }, 2, true);
            DrawLine(new Vector2(shown.End.X, shown.Position.Y), new Vector2(shown.Position.X, shown.End.Y), ink with { A = .7f }, 2, true);
        }
    }

    // K2 P4-09: a drag ends with the window's focus and drops nothing; the release that follows is no drop.
    public override void _Notification(int what)
    {
        if (what == NotificationWMWindowFocusOut && Pane != null) End(false);
    }

    // The drag follows the pointer wherever it goes, so a frame that is laid out again under it loses nothing.
    public override void _Input(InputEvent e)
    {
        if (Pane == null) return;
        switch (e)
        {
            case InputEventMouseMotion motion: Move(motion.GlobalPosition); break;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false }: End(true); break;
            case InputEventKey { Pressed: true, Keycode: Key.Escape }: End(false); GetViewport()?.SetInputAsHandled(); break;
        }
    }
}
