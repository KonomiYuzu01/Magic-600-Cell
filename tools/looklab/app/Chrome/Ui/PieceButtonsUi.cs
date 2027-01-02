using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2: the buttons beside the selected piece (PieceButtons has the rules). They take the left press on themselves and nothing
// else of the pointer, never the keyboard, and the room between them belongs to the view.
public sealed partial class PieceButtonsUi : HBoxContainer
{
    private readonly PieceButtons model; private readonly Func<TokenSet> tokens; private readonly Func<PieceButton, int, string?> why;
    private readonly Dictionary<PieceButton, Button> buttons = new();
    // Q3.1: the short names, where the view beside the piece has the room for each of them.
    private readonly NameGroup names; private bool roomy = true;

    // `why` is why a button's row cannot run now, or null. `act` runs it, or says why not.
    public PieceButtonsUi(PieceButtons model, Func<TokenSet> tokens, Func<PieceButton, int, string?> why, Action<PieceButton, int> act)
    {
        (this.model, this.tokens, this.why) = (model, tokens, why);
        (Name, Visible, MouseFilter) = ("PieceButtons", false, MouseFilterEnum.Ignore);
        AddThemeConstantOverride("separation", 2);
        foreach (var (id, _, icon, words) in PieceButtons.All)
        {
            PieceButton own = id;
            Button button = buttons[own] = ChromeWidgets.Tool(icon.Length == 0 ? own.ToString() : "", words, false, "");
            button.Name = "Piece" + own; button.ButtonMask = MouseButtonMask.Left;
            button.ButtonDown += () => model.Down(own);
            // Godot says the press before the release, and says the release also where the press ended elsewhere.
            button.Pressed += () => { if (model.Up(own) is { } piece) act(own, piece); Refresh(); };
            button.ButtonUp += model.LetGo;
            button.MouseEntered += Refresh;
            AddChild(button);
        }
        names = NameGroup.On(this, null, () => roomy);
        Dress();
    }

    // The place beside the piece for the buttons with their names, else for the icons alone.
    public PieceBox? Placed(Func<Vector2, PieceBox?> beside) { Fit(true); if (beside(Room) is { } box) return box; Fit(false); return beside(Room); }
    private void Fit(bool room) { if (roomy == room) return; roomy = room; names.Now(); }

    // The room that the buttons need.
    public Vector2 Room => GetCombinedMinimumSize() + 2 * Rim;

    // In a style whose sheets lie on the window the row stands on one of them, which begins this far outside of the buttons. It takes no press either.
    private static IControlForm? Sheet => PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) ? PartStyles.Now.Form("el.sheet") as IControlForm : null;
    private static Vector2 Rim => Sheet != null && PartStyles.Now is StyleLook look ? Vector2.One * (int)look.Size("inset") : Vector2.Zero;
    public override void _Draw() { if (Sheet is { } sheet) sheet.Draw(GetCanvasItem(), new Rect2(-Rim, Size + 2 * Rim), ControlPiece.Body, PartStates.Rest, this); }

    // Puts the buttons where the model has them, or away.
    public void Show(PieceBox? box)
    {
        if (box is { } at) { Position = new Vector2((float)at.X, (float)at.Y) + Rim; Size = Room - 2 * Rim; Refresh(); }
        Visible = box != null;
    }

    // The icons and colours of the theme.
    public void Dress()
    {
        TokenSet t = tokens();
        foreach (var (id, row, icon, _) in PieceButtons.All)
        {
            // A layer's row has no sign of its own in the table.
            if (id == PieceButton.Lock) ChromeIcons.Named(buttons[id], icon, t, t.Px("icon.small"), row, "Lock");
            else if (icon.Length > 0) ChromeIcons.Apply(buttons[id], row, t, t.Px("icon.small"));
        }
        Refresh(); QueueRedraw();
    }

    // A button whose row cannot run now is shown off and stays there; its tip says why, and so does a press.
    public void Refresh()
    {
        if (model.For is not { } piece) return; Color off = PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) ? GetThemeColor("font_disabled_color", "ToolButton") : tokens().C("text.off");
        foreach (var (id, _, _, words) in PieceButtons.All)
        {
            string? not = why(id, piece.Piece); Button button = buttons[id];
            button.TooltipText = not == null ? words : words + ". Unavailable: " + not;
            foreach (string colour in new[] { "font_color", "font_hover_color", "font_pressed_color" })
                if (not == null) button.RemoveThemeColorOverride(colour); else button.AddThemeColorOverride(colour, off);
            // It takes the press still, to say why: only its look is that of one that is off.
            ControlStates.Tell(button, not == null ? PartStates.Rest : PartStates.Disabled);
        }
    }
}
