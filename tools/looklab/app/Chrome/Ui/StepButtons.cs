using System;
using Godot;

namespace Magic600.Chrome;

// Undo and redo of the solve in the top bar. In a wide window each says what its next press does, at a width that no word
// changes, so that nothing moves under the pointer; in a narrow one the words are its tooltip and stand in the History dock.
public sealed partial class StepButtons : HBoxContainer, ISigns
{
    private readonly Func<TokenSet> tokens;
    private readonly Func<bool, string> words;
    private readonly Func<string, string?> why;
    private readonly Action<string> press;
    private Button undo = null!, redo = null!;
    private bool signs;
    public bool Signs { get => signs; set { if (signs == value) return; signs = value; Refresh(); } }

    public StepButtons(Func<TokenSet> tokens, Func<bool, string> words, Func<string, string?> why, Action<string> press)
    {
        (this.tokens, this.words, this.why, this.press, Name) = (tokens, words, why, press, "StepButtons");
        Dress();
    }

    // Made anew under other tokens; otherwise only its words change.
    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        SessionWidgets.Clear(this);
        AddChild(undo = Tool(SessionRows.Undo, "UndoButton")); AddChild(redo = Tool(SessionRows.Redo, "RedoButton"));
        Refresh();
    }

    private Button Tool(string row, string name)
    {
        Button button = SessionWidgets.FaceTool(row, "", tokens(), () => press(row)); button.Name = name; HelpTopics.Mark(button, row);
        return button;
    }

    public override void _EnterTree() { GetViewport().SizeChanged += Refresh; Refresh(); }
    public override void _ExitTree() => GetViewport().SizeChanged -= Refresh;

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        bool room = !signs && IsInsideTree() && NextSteps.HasRoom(GetViewportRect().Size.X, tokens().Px("control.height"));
        Say(undo, true, room); Say(redo, false, room);
    }

    // Off, with the reason, while it can do nothing; else the tooltip says what it does.
    internal static void Say(Button button, string words, string? why, string key) => (button.Disabled, button.TooltipText) = (why != null, why ?? $"{words} ({key})");

    private void Say(Button button, bool back, bool room)
    {
        string row = back ? SessionRows.Undo : SessionRows.Redo; TokenSet t = tokens();
        Say(button, words(back), why(row), back ? "Ctrl+Z" : "Ctrl+Y");
        // In a wide window the words take the icon's place, and with it the short name below it (Q3.1). In a
        // narrow one the short name makes its own room, so the least size goes back first.
        button.CustomMinimumSize = Vector2.Zero;
        if (room)
        {
            ChromeIcons.Bare(button); button.Text = words(back); button.CustomMinimumSize = new Vector2(t.Px("control.height") * 6, 0);
        }
        else { ChromeIcons.Apply(button, row, t, t.Px("icon.small")); if (signs) button.AccessibilityName = words(back); }
        (button.ClipText, button.TextOverrunBehavior, button.Alignment) = (room, room ? TextServer.OverrunBehavior.TrimEllipsis : TextServer.OverrunBehavior.NoTrimming, room ? HorizontalAlignment.Left : HorizontalAlignment.Center);
    }
}
