using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// What holds a turn or a word back, over the views where the hand was (HeldLine has the rules and the words). It takes the left press on its own
// buttons. The keyboard comes with the two rows that ask for it or by Tab, and goes back to the view that was chosen. It turns no view itself.
public sealed partial class HeldLineUi : PanelContainer
{
    private readonly HeldLine line; private readonly Func<TokenSet> tokens; private readonly Action back;
    private readonly VBoxContainer rows = new() { Name = "HeldRows" };
    private readonly List<HeldButton> looks = new();
    private HeldButton? close, more;
    private bool due = true;
    // How many lines of text one reason has at most; the whole of it is in the tooltip.
    private const int Lines = 3;
    // Where the last press of the pointer was, or null where a key came after it.
    private Vector2? hand;
    // What was said when the box was put where it stands (HeldLine.Said).
    private int said;
    // The views in which the box had no room, or null: it waits until they are others.
    private PieceBox[]? tight;

    /// <summary>back: gives the keyboard to the view that was chosen last.</summary>
    public HeldLineUi(HeldLine line, Func<TokenSet> tokens, Action back)
    {
        (this.line, this.tokens, this.back) = (line, tokens, back);
        (Name, Visible, MouseFilter, ThemeTypeVariation) = ("HeldLine", false, MouseFilterEnum.Stop, "OverlayBox");
        AddChild(rows);
    }

    // The frame takes its parts out of the window and puts them back each time it builds itself.
    public override void _EnterTree() { line.Changed -= Again; line.Changed += Again; due = true; }
    public override void _ExitTree() { line.Changed -= Again; }
    private void Again() => due = true;

    /// <summary>The icons, inks and sizes of the theme are others.</summary>
    public void Dress() => due = true;

    // The press itself is somebody else's: here only its place counts, on a canvas that lies on the window as the frame does.
    public override void _Input(InputEvent input)
    {
        if (input is InputEventMouseButton { Pressed: true } press) { Reach(Holds); if (!Visible || !GetGlobalRect().HasPoint(press.GlobalPosition)) hand = press.GlobalPosition; }
        else if (input is InputEventKey { Pressed: true } key && !key.IsEcho()) { Reach(true); if (!Holds) hand = null; }
    }
    // While the pointer presses, the buttons take no keyboard from the view or the field that has it. The next key makes Tab reach them.
    private void Reach(bool keys) { foreach (HeldButton? one in looks.Append(more).Append(close)) if (one != null) one.FocusMode = keys ? FocusModeEnum.All : FocusModeEnum.None; }
    private bool Holds => GetViewport()?.GuiGetFocusOwner() is { } owner && IsAncestorOf(owner);

    /// <summary>Whether the next step has to know where the views are.</summary>
    public bool Wants => due || Visible || tight != null;

    /// <summary>The solver asked for the lines: the keyboard is on them once they stand.</summary>
    public void Ask() => asked = due = true;
    private bool asked;

    /// <summary>One step of the window. views: the views as they are drawn now, in this layer's own pixels; cap: where one of them shows the cap of the turn that
    /// was held back, for a key. Nothing is made or moved while nothing is said anew and the box still stands in a view.</summary>
    public void Step(IReadOnlyList<PieceBox> views, Func<(double X, double Y)?> cap)
    {
        bool inside = Visible && views.Any(view => view.Holds(new PieceBox(Position.X, Position.Y, Size.X, Size.Y)));
        if (!due && (Visible ? inside : tight == null || views.SequenceEqual(tight))) return;
        bool stood = Visible, kept = Holds || asked; (due, asked, tight) = (false, false, null);
        if (line.Shown.Count == 0) { Visible = false; Clear(); if (kept) back(); return; }
        Fill();
        Vector2 need = GetCombinedMinimumSize();
        Vector2? at = hand is { } press ? GetParentControl()!.GetGlobalTransform().AffineInverse() * press : null;
        // What stands stays where it is while its words change. What is said anew stands where the hand was then.
        PieceBox own = new(Position.X, Position.Y, need.X, need.Y);
        PieceBox? box = stood && said == line.Said && views.Any(view => view.Holds(own)) ? own : HeldLine.Place(at is { } point ? (point.X, point.Y) : cap(), views, need.X, need.Y, tokens().Px("space.4"));
        (Visible, said, tight) = (box != null, line.Said, box == null ? views.ToArray() : null);
        if (box is { } place) (Position, Size) = (new Vector2((float)place.X, (float)place.Y), need);
        if (kept) if (Visible) Take(); else back();
    }

    private void Clear() { SessionWidgets.Clear(rows); looks.Clear(); close = more = null; }

    private void Fill()
    {
        Clear(); TokenSet t = tokens(); float wide = t.Px("dock.width"); int gap = t.Px("space.2");
        rows.AddThemeConstantOverride("separation", t.Px("space.1"));
        foreach (int at in line.Shown)
        {
            int own = at; var row = new HBoxContainer { Name = "Held" + own }; row.AddThemeConstantOverride("separation", gap);
            Label words = ChromeWidgets.Text(line.Words(own)); words.Name = "HeldWords"; words.TooltipText = line.Words(own); words.MouseFilter = MouseFilterEnum.Pass; row.AddChild(words);
            var look = new HeldButton("HeldLook" + own, HeldLine.LookWord, line.Tip(own), key => Key(key)) { Disabled = line.Next(own) is null, SizeFlagsVertical = SizeFlags.ShrinkCenter };
            look.Pressed += () => line.Look(own, look.ByKey ? UserEvent.Key("Enter") : UserEvent.Click("look"));
            row.AddChild(look); looks.Add(look); rows.AddChild(row); Fit(words, wide);
        }
        var foot = new HBoxContainer { Name = "HeldFoot" }; foot.AddThemeConstantOverride("separation", gap);
        more = line.More is { } rest ? new HeldButton("HeldMore", rest, HeldLine.MoreTip, key => Key(key)) : null;
        if (more != null) { more.Pressed += () => line.Turn(UserEvent.Click("more")); foot.AddChild(more); }
        foot.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore });
        close = new HeldButton("HeldClose", HeldLine.CloseWord, "Put these lines away; nothing of the puzzle or the row changes", key => Key(key)); close.Pressed += () => line.Close(UserEvent.Click("close"));
        foot.AddChild(close); rows.AddChild(foot);
    }

    // As wide as the words, up to the width of a dock, and as high as their lines: a label that wraps says its height only once it was laid out.
    private static void Fit(Label words, float wide)
    {
        float width = Math.Min(wide, Mathf.Ceil((float)ChromeWidgets.Needed(words))); Vector2 inset = words.GetThemeStylebox("normal").GetMinimumSize();
        (words.AutowrapMode, words.MaxLinesVisible, words.TextOverrunBehavior) = (TextServer.AutowrapMode.WordSmart, Lines, TextServer.OverrunBehavior.TrimEllipsis);
        words.CustomMinimumSize = new Vector2(width, NumberKeeper.Fold(words.GetThemeFont("font"), words.GetThemeFontSize("font_size"), words.Text, width, Lines, words.GetThemeConstant("line_spacing")).High) + inset;
    }

    /// <summary>The keyboard is on the line that the keys are at: Enter looks, Up and Down go through the lines, Esc puts them away.</summary>
    public void Take()
    {
        Reach(true);
        HeldButton? on = looks.ElementAtOrDefault(line.Shown.ToList().IndexOf(line.At)); on = on is { Disabled: false } ? on : close;
        Callable.From(() => { if (on != null && IsInstanceValid(on) && on.IsVisibleInTree()) on.GrabFocus(); }).CallDeferred();
    }

    private void Key(string key)
    {
        if (key == "Escape") line.Close(UserEvent.Key("Escape")); else line.Move(key == "Up" ? -1 : 1);
    }
}

// A button of the lines: the keys that press it, and those that go through the lines. A press with the
// mouse leaves the keyboard where it was (HeldLineUi.Reach).
internal sealed partial class HeldButton : Button, IKeepsKeys
{
    private readonly Action<string> key; private bool mouse;
    public HeldButton(string name, string text, string tip, Action<string> key)
    {
        this.key = key; (Name, Text, TooltipText, ThemeTypeVariation, FocusMode, ButtonMask) = (name, text, tip, "ToolButton", FocusModeEnum.All, MouseButtonMask.Left);
    }
    public bool ByKey => !mouse;
    public bool Keeps(string name) => name is "Up" or "Down" or "Escape" || CommitHand.Presses(name, !Disabled);
    public override void _GuiInput(InputEvent input)
    {
        if (input is InputEventMouseButton { Pressed: true }) mouse = true;
        if (input is not InputEventKey { Pressed: true } press) return;
        mouse = false; string? to = press.Keycode switch { Godot.Key.Up => "Up", Godot.Key.Down => "Down", Godot.Key.Escape => "Escape", _ => null };
        if (to == null) return;
        AcceptEvent(); key(to);
    }
}
