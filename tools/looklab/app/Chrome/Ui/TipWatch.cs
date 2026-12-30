using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Optional hook for a tall or wide control to name the row or part under the pointer.
public interface ITipPart { Rect2? TipPartAt(Vector2 local); }

// K2 (F27, F32, A-38, A-39): one placement rule for every tooltip at open and on word change.
// Watches SceneTree.NodeAdded permanently (zero per-frame cost while no tooltip is open); a tiny
// non-processing input watcher clears post-Escape suppression on real pointer motion.
public static class TipWatch
{
    private const string Look = "TooltipPanel";
    private static readonly TipSession session = new();
    private static ChromeOverlay? over;
    private static SceneTree? tree;
    private static PopupPanel? shown;
    private static TipInputWatcher? watcher;

    // Whether a tooltip may stand: over an open overlay only the overlay's own does.
    public static bool Stands(bool open, bool own) => !open || own;

    // Takes away what is up: Escape and an inline question call this, suppressing re-open until the pointer moves.
    public static void Clear(Node of)
    {
        if (!of.IsInsideTree()) return;
        Watch(of.GetTree());
        session.Cleared();
        if (shown != null && GodotObject.IsInstanceValid(shown)) shown.Free();
        shown = null;
        var found = new List<Window>();
        CollectTips(of.GetTree().Root, found);
        foreach (Window tip in found) if (GodotObject.IsInstanceValid(tip)) tip.Free();
    }

    // F32: keeps a standing tooltip's words current and applies the same placement rule; returns in one check when none is up.
    public static void Follow(Control? hovered, Vector2 pointer)
    {
        if (tree == null && hovered is { } start && start.IsInsideTree()) Watch(start.GetTree());
        var pt = new TipPoint(pointer.X, pointer.Y);
        if (shown == null || !GodotObject.IsInstanceValid(shown) || !shown.Visible)
        {
            shown = null;
            session.Follow(null, "", pt);
            return;
        }
        PopupPanel tip = shown;
        if (tip.GetChildren().OfType<Label>().FirstOrDefault() is not { } words) return;
        Control? targetHovered = hovered;
        Vector2 localPointer = pointer;
        Vector2 applyPointer = pointer;
        if (tip.GetParent() is Control owner && owner.GetWindow() is { } ownerWin && owner.GetTree().Root is { } root
            && ownerWin != root && (hovered == null || hovered.GetWindow() != ownerWin))
        {
            // Owner lives in a subwindow (e.g., PopupMenu): root's hovered/pointer are stale while subwindow takes input.
            Vector2 ownMouse = ownerWin.GetMousePosition();
            if (!ownerWin.GetVisibleRect().HasPoint(ownMouse)) return;
            targetHovered = ownerWin.GuiGetHoveredControl();
            localPointer = ownMouse;
            Vector2 ownerOrg = ScreenOrigin(ownerWin), rootOrg = ScreenOrigin(root);
            TipPoint inRoot = TipPlace.SubwindowPointer(new TipPoint(ownMouse.X, ownMouse.Y), new TipPoint(ownerOrg.X, ownerOrg.Y), new TipPoint(rootOrg.X, rootOrg.Y));
            applyPointer = new Vector2((float)inRoot.X, (float)inRoot.Y);
        }
        var followPt = new TipPoint(applyPointer.X, applyPointer.Y);
        string now = Now(targetHovered, localPointer);
        TipFollowAction action = session.Follow(tip.GetInstanceId(), now, followPt, words.Text);
        if (action is TipFollowAction.Keep or TipFollowAction.Ignore) return;
        if (action == TipFollowAction.Close) { tip.Free(); return; }
        words.AutowrapMode = TextServer.AutowrapMode.Off;
        words.CustomMinimumSize = Vector2.Zero;
        words.MaxLinesVisible = -1;
        words.TextOverrunBehavior = TextServer.OverrunBehavior.NoTrimming;
        words.Text = now;
        tip.ResetSize();
        Apply(tip, targetHovered, applyPointer);
    }

    // The tooltip as the engine looks for it: the control's own, or that of the first one around it that has one.
    private static string Now(Control? control, Vector2 pointer)
    {
        for (; control != null; control = control.GetParentControl())
        {
            if (control.GetTooltip(control.GetGlobalTransform().AffineInverse() * pointer) is { Length: > 0 } words) return words;
            if (control.TopLevel || control.MouseFilter == Control.MouseFilterEnum.Stop) break;
        }
        return "";
    }

    internal static void Open(ChromeOverlay overlay)
    {
        if (!overlay.IsInsideTree()) return;
        Clear(overlay);
        session.Unsuppress();
        over = overlay;
    }

    private static void Watch(SceneTree target)
    {
        if (ReferenceEquals(tree, target)) return;
        Detach();
        tree = target;
        tree.NodeAdded += Made;
        watcher = new TipInputWatcher();
        if (target.Root.IsNodeReady()) target.Root.AddChild(watcher, false, Node.InternalMode.Back);
        else target.Root.CallDeferred(Node.MethodName.AddChild, watcher, false, (int)Node.InternalMode.Back);
    }

    internal static void Detach()
    {
        if (tree != null) tree.NodeAdded -= Made;
        (tree, over, shown, watcher) = (null, null, null, null);
    }

    internal static void PointerMoved(Vector2 position) => session.Moved(new TipPoint(position.X, position.Y));

    private static bool IsTip(Window window) => window.ThemeTypeVariation == Look;

    private static void CollectTips(Node node, List<Window> found)
    {
        if (node is PopupPanel tip && IsTip(tip)) found.Add(tip);
        for (int i = 0; i < node.GetChildCount(true); i++) CollectTips(node.GetChild(i, true), found);
    }

    private static void FreeLater(Window tip) =>
        Callable.From(() => { if (GodotObject.IsInstanceValid(tip)) tip.Free(); }).CallDeferred();

    // The engine shows a tooltip right after adding it, so rejection frees it and placement seats it before draw.
    private static void Made(Node node)
    {
        if (node is not PopupPanel tip || !IsTip(tip)) return;
        bool overlayOpen = over != null && GodotObject.IsInstanceValid(over) && over.IsOpen;
        if (!overlayOpen) over = null;
        if (over != null)
        {
            if (!Stands(true, over.IsAncestorOf(tip))) { FreeLater(tip); return; }
        }
        // Motion inside an embedded subwindow does not reach root's watcher; refresh pointer if it moved there.
        if (session.Suppressed && tip.GetParent() is Control parent && parent.GetWindow() is { } ownWin && parent.GetTree().Root is { } root && ownWin != root)
        {
            Vector2 ownMouse = ownWin.GetMousePosition();
            if (ownWin.GetVisibleRect().HasPoint(ownMouse))
            {
                Vector2 inRoot = ownMouse + ScreenOrigin(ownWin) - ScreenOrigin(root);
                session.Moved(new TipPoint(inRoot.X, inRoot.Y));
            }
        }
        ulong id = tip.GetInstanceId();
        TipOpenResult result = session.TryOpen(id, overlayOpen, over == null || over.IsAncestorOf(tip));
        if (result.Decision == TipDecision.Reject) { FreeLater(tip); return; }
        if (shown != null && shown != tip && GodotObject.IsInstanceValid(shown)) shown.Free();
        shown = tip;
        tip.TreeExiting += () => { if (shown == tip) shown = null; session.Closed(id); };
        Callable.From(() => Apply(tip)).CallDeferred();
    }

    private static void Apply(Window tip, Control? hovered = null, Vector2? at = null)
    {
        if (!GodotObject.IsInstanceValid(tip) || !tip.IsInsideTree() || !tip.Visible) return;
        tip.SetFlag(Window.Flags.MousePassthrough, true);
        tip.Unfocusable = true;
        Label? words = tip.GetChildren().OfType<Label>().FirstOrDefault();
        if (words != null) words.MouseFilter = Control.MouseFilterEnum.Ignore;
        Control? owner = tip.GetParent() as Control ?? hovered;
        if (owner == null) return;
        Window root = owner.GetTree().Root;
        Window ownerWin = owner.GetWindow();
        Window hostWin = HostWindow(ownerWin);
        Vector2 tipOrigin = tip.IsEmbedded() ? (Vector2)EmbedRoot(tip).Position : Vector2.Zero;
        Vector2 ownerOffset = ScreenOrigin(ownerWin) - tipOrigin;
        Vector2 hostOffset = ScreenOrigin(hostWin) - tipOrigin;
        Vector2 rootOffset = ScreenOrigin(root) - tipOrigin;
        Rect2 winRect = new(hostWin.GetVisibleRect().Position + hostOffset, hostWin.GetVisibleRect().Size);
        if (!tip.IsEmbedded() && DisplayServer.ScreenGetUsableRect(tip.CurrentScreen) is { Size.X: > 0, Size.Y: > 0 } usable)
            winRect = winRect.Intersection(usable);
        TipRect control = VisibleRect(owner, ownerWin, ownerOffset);
        Vector2 pointer = PointerInTipSpace(ownerWin, root, control, at, ownerOffset, rootOffset);
        var ptr = new TipPoint(pointer.X, pointer.Y);
        Vector2 pointerInOwner = pointer - ownerOffset;
        TipRect? part = owner is ITipPart parts && parts.TipPartAt(owner.GetGlobalTransform().AffineInverse() * pointerInOwner) is { Size.X: > 0, Size.Y: > 0 } local
            ? ToTipRect(new Rect2(owner.GlobalPosition + local.Position + ownerOffset, local.Size)) : null;
        TipRect window = ToTipRect(winRect);
        if (words != null) { words.MaxLinesVisible = -1; words.TextOverrunBehavior = TextServer.OverrunBehavior.NoTrimming; }
        TipSize desired = new(tip.Size.X, tip.Size.Y);
        TipLayout layout = TipPlace.Place(control, desired, window, ptr, part);
        bool sized = false;
        if (layout.WrapWidth > 0 && words != null)
        {
            (float innerW, TipSize wrapped) = MeasureWrapped(tip, words, layout.WrapWidth);
            words.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            words.CustomMinimumSize = new Vector2(innerW, 0);
            layout = TipPlace.Place(control, wrapped, window, ptr, part);
            desired = wrapped;
            sized = true;
        }
        if (words != null && (!layout.Fits || desired.Height > layout.Box.Height + 0.5))
        {
            Vector2 chrome = tip.GetThemeStylebox("panel").GetMinimumSize() + words.GetThemeStylebox("normal").GetMinimumSize();
            float chromeY = Math.Max(chrome.Y, Math.Max(0, tip.Size.Y - words.Size.Y));
            Font font = words.GetThemeFont("font");
            int fontSize = words.GetThemeFontSize("font_size");
            int spacing = words.GetThemeConstant("line_spacing");
            words.MaxLinesVisible = TipPlace.FitLines(layout.Box.Height, chromeY, font.GetHeight(fontSize), spacing);
            words.TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis;
            desired = new TipSize(Math.Min(desired.Width, layout.Box.Width), Math.Min(desired.Height, layout.Box.Height));
            sized = true;
        }
        TipRect seated = TipPlace.SeatInWindow(layout.Box, desired, window);
        if (sized || desired.Width > window.Width + 0.5 || desired.Height > window.Height + 0.5)
            tip.Size = new Vector2I((int)Math.Ceiling(seated.Width), (int)Math.Ceiling(seated.Height));
        tip.Position = new Vector2I((int)Math.Round(seated.Left), (int)Math.Round(seated.Top));
        session.Placed(tip.GetInstanceId(), words?.Text ?? "", seated);
    }

    private static (float InnerWidth, TipSize Outer) MeasureWrapped(Window tip, Label words, double wrapWidth)
    {
        Vector2 chrome = tip.GetThemeStylebox("panel").GetMinimumSize() + words.GetThemeStylebox("normal").GetMinimumSize();
        float chromeX = Math.Max(chrome.X, Math.Max(0, tip.Size.X - words.Size.X));
        float chromeY = Math.Max(chrome.Y, Math.Max(0, tip.Size.Y - words.Size.Y));
        float innerW = Math.Max(40f, (float)Math.Floor(wrapWidth - chromeX));
        Font font = words.GetThemeFont("font");
        int fontSize = words.GetThemeFontSize("font_size");
        int spacing = words.GetThemeConstant("line_spacing");
        TextServer.LineBreakFlag flags = TextServer.LineBreakFlag.Mandatory | TextServer.LineBreakFlag.WordBound | TextServer.LineBreakFlag.Adaptive;
        Vector2 text = font.GetMultilineStringSize(words.Text, words.HorizontalAlignment, innerW, fontSize, -1, flags);
        float lineH = Math.Max(1f, font.GetHeight(fontSize));
        int lines = Math.Max(1, (int)Math.Round(text.Y / lineH));
        float outerW = (float)Math.Ceiling(Math.Min(wrapWidth, innerW + chromeX));
        float outerH = (float)Math.Ceiling(text.Y + Math.Max(0, lines - 1) * spacing + chromeY);
        return (innerW, new TipSize(outerW, outerH));
    }

    private static Vector2 PointerInTipSpace(Window ownerWin, Window root, TipRect control, Vector2? at, Vector2 ownerOffset, Vector2 rootOffset)
    {
        if (at is { } passed) return passed + rootOffset;
        if (ownerWin != root)
        {
            Vector2 ownMouse = ownerWin.GetMousePosition();
            if (ownerWin.GetVisibleRect().HasPoint(ownMouse)) return ownMouse + ownerOffset;
            return new Vector2((float)(control.Left + control.Width * .5), (float)(control.Top + control.Height * .5));
        }
        return (session.LastPointer is { } last ? new Vector2((float)last.X, (float)last.Y) : root.GetMousePosition()) + rootOffset;
    }

    private static Window EmbedRoot(Window window)
    {
        while (window.IsEmbedded() && window.GetParent()?.GetWindow() is { } parent) window = parent;
        return window;
    }

    private static Window HostWindow(Window ownerWin)
    {
        Window host = ownerWin;
        while (host is Popup && host.GetParent()?.GetWindow() is { } parent) host = parent;
        return host;
    }

    private static Vector2 ScreenOrigin(Window window) =>
        window.IsEmbedded() ? (Vector2)EmbedRoot(window).Position + (Vector2)window.Position : (Vector2)window.Position;

    private static TipRect VisibleRect(Control control, Window ownerWin, Vector2 offset)
    {
        Rect2 rect = control.GetGlobalRect().Intersection(ownerWin.GetVisibleRect());
        for (Node? parent = control.GetParent(); parent is Control around; parent = parent.GetParent())
            if (around is ScrollContainer || around.ClipContents) rect = rect.Intersection(around.GetGlobalRect());
        return ToTipRect(new Rect2(rect.Position + offset, rect.Size));
    }

    private static TipRect ToTipRect(Rect2 r) => new(r.Position.X, r.Position.Y, r.Size.X, r.Size.Y);
}

internal sealed partial class TipInputWatcher : Node
{
    public override void _Ready() { SetProcess(false); SetPhysicsProcess(false); }
    public override void _Input(InputEvent input) { if (input is InputEventMouseMotion motion) TipWatch.PointerMoved(motion.Position); }
    public override void _ExitTree() => TipWatch.Detach();
}
