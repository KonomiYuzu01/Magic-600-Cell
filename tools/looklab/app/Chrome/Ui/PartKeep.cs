using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// What a control gives up when it is taken out of the window's tree and has again in its next place (K0, step 5): the keyboard, the selection,
// and the place in its scrolls. Its text, its caret and its own undo are the control's, which is the same one before and after.
internal sealed class PartKeep
{
    private readonly Viewport? port;
    private readonly Control? field;
    private readonly bool editing, deselects;
    private readonly List<(ScrollContainer Scroll, Vector2I At)> within = new();
    private readonly List<(Control Body, Vector2I At)> around = new();

    // Whether a text in the middle of an input method would be cut off. The frame then waits with a rebuild that can wait.
    public static bool Composing(Viewport? port) => port?.GuiGetFocusOwner() switch { TextEdit text => text.HasImeText(), LineEdit line => line.HasImeText(), _ => false };

    // `bodies` are about to leave their places. A field or a part's list in one of them has the keyboard again afterwards; anything else only where `all` says
    // so, since a button that kept it would take the keys of the views.
    // `owed`: what an earlier way could not give back, since nobody saw the field where it came to.
    public PartKeep(Viewport? port, IEnumerable<(Control Body, bool All)> bodies, Control frame, PartKeep? owed = null)
    {
        this.port = port; if (port == null) return;
        Control? owner = port.GuiGetFocusOwner();
        foreach (var (body, all) in bodies)
        {
            if (!GodotObject.IsInstanceValid(body) || !body.IsInsideTree()) continue;
            if (owner != null && (all || owner is TextEdit or LineEdit or IOwnKeys or PartLines or IPartList) && (body == owner || body.IsAncestorOf(owner))) field = owner;
            foreach (ScrollContainer scroll in body.FindChildren("*", nameof(ScrollContainer), true, false).OfType<ScrollContainer>().Concat(body is ScrollContainer own ? new[] { own } : Array.Empty<ScrollContainer>()))
                if (Of(scroll) is var at && at != Vector2I.Zero) within.Add((scroll, at));
            // The scroll round it is the frame's, and is made anew.
            if (Round(body, frame) is { } outer && Of(outer) is var place && place != Vector2I.Zero) around.Add((body, place));
        }
        if (field == null && owed?.field is { } waits && GodotObject.IsInstanceValid(waits) && bodies.Any(one => one.Body == waits || one.Body.IsAncestorOf(waits))) (field, editing) = (waits, owed.editing);
        switch (field)
        {
            case TextEdit text: if (text.HasImeText()) text.ApplyIme(); (deselects, text.DeselectOnFocusLossEnabled) = (text.DeselectOnFocusLossEnabled, false); break;
            case LineEdit line: if (line.HasImeText()) line.ApplyIme(); editing |= line.IsEditing(); (deselects, line.DeselectOnFocusLossEnabled) = (line.DeselectOnFocusLossEnabled, false); break;
        }
    }

    // They stand in their new places. A field that is on no screen now does not take the keyboard, and keeps the rest until it is shown:
    // false then, and the next way, or the same one once more, still has it to give.
    public bool Back(Control frame)
    {
        if (port == null) return true;
        bool seen = field == null || !GodotObject.IsInstanceValid(field) || field.IsInsideTree() && field.IsVisibleInTree();
        if (field != null && GodotObject.IsInstanceValid(field))
        {
            if (field.IsInsideTree() && field.IsVisibleInTree() && field.GetViewport().GuiGetFocusOwner() == null) field.GrabFocus();
            switch (field)
            {
                case TextEdit text: text.DeselectOnFocusLossEnabled = deselects; break;
                case LineEdit line: if (editing && line.HasFocus() && !line.IsEditing()) line.Edit(); line.DeselectOnFocusLossEnabled = deselects; break;
            }
        }
        // A scroll that is out of the tree now keeps its place by itself.
        foreach (var (scroll, at) in within) if (GodotObject.IsInstanceValid(scroll) && scroll.IsInsideTree()) Reach(scroll, at);
        foreach (var (body, at) in around) if (GodotObject.IsInstanceValid(body) && body.IsInsideTree() && Round(body, frame) is { } outer) Reach(outer, at);
        return seen;
    }

    internal static Vector2I Of(ScrollContainer scroll) => new(scroll.ScrollHorizontal, scroll.ScrollVertical);
    internal static ScrollContainer? Round(Control body, Control? frame)
    {
        for (Node? at = body.GetParent(); at != null && at != frame; at = at.GetParent()) if (at is ScrollContainer scroll) return scroll;
        return null;
    }

    // A scroll takes a place only once its content has its height, which the layout finds within the same step. After a moment it is left where it
    // is: the content may be shorter now, and a later change of it is no reason to jump.
    internal static void Reach(ScrollContainer scroll, Vector2I at)
    {
        foreach ((ScrollBar bar, int want) in new (ScrollBar, int)[] { (scroll.GetVScrollBar(), at.Y), (scroll.GetHScrollBar(), at.X) })
        {
            if (want <= 0) continue;
            bool there = false;
            void Try()
            {
                if (there || !GodotObject.IsInstanceValid(bar) || bar.MaxValue - bar.Page + .5 < want) return;
                there = true; bar.Value = want;
            }
            bar.Changed += Try; Try();
            scroll.GetTree().CreateTimer(.1).Timeout += () => { there = true; if (GodotObject.IsInstanceValid(bar)) bar.Changed -= Try; };
        }
    }
}
