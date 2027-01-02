using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

/// <summary>
/// The place that a control has in the main window, where the control may stand in the second one (ADR-D01.86). The frame holds the place, which
/// it takes out and puts back at each rebuild, so that a rebuild leaves a control in the second window alone. While the control is there, its
/// place says so and has the button that brings it back. The keyboard, the selection and the scrolls go with the control, both ways.
/// </summary>
public sealed partial class LeavingSeat : VBoxContainer, ISurfaceBody
{
    private readonly ISurfaceBody? part;
    private readonly Action? tells;
    private readonly VBoxContainer away = new() { Name = "Away", SizeFlagsVertical = SizeFlags.ExpandFill };
    private PartKeep? keep;
    // Where the seat round it was scrolled to when the control left.
    private Vector2I scrolled;

    public Control Held { get; }

    /// <param name="words">How the main window calls it now.</param>
    /// <param name="part">Hears of each way too. A part's own Leave and Home move nothing: this place does.</param>
    /// <param name="tells">Gives the control's text to its document.</param>
    public LeavingSeat(Control held, Func<string> words, Action back, ISurfaceBody? part = null, Action? tells = null)
    {
        (Held, this.part, this.tells) = (held, part, tells);
        Name = "Leaving_" + held.Name; SizeFlagsHorizontal = SizeFlagsVertical = SizeFlags.ExpandFill;
        TreeEntered += Scrolls; VisibilityChanged += Scrolls;
        VisibilityChanged += () => { if (away.Visible && away.GetChildCount() > 0) Say(words()); };
        away.AddChild(ChromeBody.PaneState("notdrawn", Surfaces.IsAway(words())));
        Button brings = ChromeWidgets.Tool("Bring it back", "Closes the second window. Its text comes along."); brings.Name = BackButton; brings.SizeFlagsHorizontal = SizeFlags.ShrinkCenter; brings.Pressed += back; away.AddChild(brings);
        AddChild(away); ChromeWidgets.Detach(held); held.SizeFlagsHorizontal = held.SizeFlagsVertical = SizeFlags.ExpandFill; Stand(this);
    }
    public const string BackButton = "BringBack";

    private void Say(string now)
    {
        if (away.FindChildren("*", nameof(Label), true, false).OfType<Label>().FirstOrDefault() is { } line && line.Text != Surfaces.IsAway(now)) line.Text = Surfaces.IsAway(now);
    }

    public bool IsHome => Held.GetParent() == this;

    public string? Settle()
    {
        switch (Field())
        {
            case TextEdit text when text.HasImeText(): text.ApplyIme(); break;
            case LineEdit line when line.HasImeText(): line.ApplyIme(); break;
        }
        tells?.Invoke(); return part?.Settle();
    }

    public void Leave()
    {
        part?.Leave();
        // A field that loses the focus gives up its selection, and a control that is taken out loses the focus.
        if (Held.IsInsideTree()) keep = new PartKeep(Held.GetViewport(), new[] { (Held, true) }, this, keep);
        if (IsHome && PartKeep.Round(this, null) is { } outer) scrolled = PartKeep.Of(outer);
        ChromeWidgets.Detach(Held); away.Visible = true;
    }

    // The scroll round this place is the frame's, and may be out of the tree now.
    private void Scrolls()
    {
        if (scrolled == Vector2I.Zero || !IsHome || !IsVisibleInTree() || PartKeep.Round(this, null) is not { } outer) return;
        PartKeep.Reach(outer, scrolled); scrolled = Vector2I.Zero;
    }

    public bool Home()
    {
        // The part says first whether it comes. What it had in the other window is kept for that one then, and is given to no place that it leaves again.
        if (part?.Home() == false) return false;
        if (!Stand(this)) { part?.Leave(); return false; }
        Scrolls(); return true;
    }
    /// <summary>It came to a place that nobody saw, and its field has not had the keyboard again.</summary>
    public bool Owes => keep != null;
    /// <summary>The window is laid out again: a field that is seen now has the keyboard.</summary>
    public void Again() { if (IsHome && keep?.Back(this) != false) keep = null; }

    /// <summary>The control stands in <paramref name="into"/>, as it was where it stood before. The second window takes it so.</summary>
    public bool Stand(Control into)
    {
        if (Held.GetParent() is { } old && old != into) return false;
        if (Held.GetParent() == null) into.AddChild(Held);
        away.Visible = !IsHome; if (keep?.Back(into) != false) keep = null;
        return Held.GetParent() == into;
    }

    /// <summary>The places of a surface: one, or those of the parts that leave together, in their order.</summary>
    public static IReadOnlyList<LeavingSeat> Of(ISurfaceBody body) => body switch
        { LeavingSeat one => new[] { one }, PartsTogether unit => unit.Parts.SelectMany(Of).ToArray(), _ => Array.Empty<LeavingSeat>() };

    // The control's own field that has the keys of the window where it stands, or null.
    private Control? Field() => Held.IsInsideTree() && Held.GetViewport().GuiGetFocusOwner() is { } owner && (owner == Held || Held.IsAncestorOf(owner)) ? owner : null;
}
